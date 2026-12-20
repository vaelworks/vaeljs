//! Isolated same-engine (QuickJS) JavaScript policy VM service.
//!
//! Spawned only when a permission policy source is configured. One
//! dedicated owner thread runs a minimal `rquickjs::Runtime` + `Context`
//! with no host functions, no guest modules and no I/O (and no Tokio).
//! The policy script registers authorizers through the
//! policy-VM-only `Vael.permissions` facade; the service is then
//! registered on the runtime's `PermissionEngine` as a [`PermissionHook`]
//! (authorizers) and [`PermissionObserver`] (audit listeners). Static
//! rules and earlier Rust hooks are evaluated by the engine first, so a
//! JS authorizer can never override a deny. Guest code runs in a
//! different QuickJS runtime and starts locked, so prototype tampering
//! in the guest has no effect here.

use std::ffi::CStr;
use std::mem::MaybeUninit;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, SyncSender, TrySendError};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use rquickjs::{Ctx, Function, Object, Persistent, Value, qjs};
use vaeljs_module_policy::permissions::{
    DecisionBy, Effect, PermissionAudit, PermissionDecision, PermissionDetail, PermissionDomain,
    PermissionError, PermissionEvent, PermissionHook, PermissionObserver, PermissionRule,
    PermissionState, VAEL_PERMISSION_INVALID_CODE, VAEL_PERMISSION_LIMIT_CODE,
    VAEL_PERMISSIONS_SEALED_CODE, Verb, expand_revocation_verbs,
};

/// Maximum authorizer/audit listeners per policy tree.
pub(crate) const MAX_POLICY_LISTENERS: usize = 128;
/// Maximum queued (not yet dispatched) policy decisions.
pub(crate) const MAX_QUEUED_DECISIONS: usize = 256;
/// Per-decision deadline, including queue time.
pub(crate) const POLICY_DECISION_DEADLINE: Duration = Duration::from_millis(250);
/// Initialization handshake deadline.
const POLICY_INIT_DEADLINE: Duration = Duration::from_secs(5);
/// Maximum retained deny-reason length (characters).
const MAX_REASON_CHARS: usize = 256;
/// Maximum serialized event JSON handed to the policy VM (64 KiB).
const MAX_EVENT_JSON_BYTES: usize = 64 * 1024;
/// Maximum own keys inspected on one raw decision return value.
const MAX_OWN_KEYS: usize = 8;
/// QuickJS memory limit for the policy runtime (32 MiB).
const POLICY_MEMORY_LIMIT_BYTES: usize = 32 * 1024 * 1024;
/// QuickJS stack limit for the policy runtime (1 MiB).
const POLICY_MAX_STACK_BYTES: usize = 1024 * 1024;
/// Queued audit records on the independent best-effort channel.
const MAX_QUEUED_AUDITS: usize = 256;

enum Request {
    Decide {
        seq: u64,
        deadline: Instant,
        event: PermissionEvent,
        reply: mpsc::Sender<PermissionDecision>,
    },
}

/// Shared watchdog state between the owner thread, the dedicated watchdog
/// thread, and synchronous callers. `active_seq` identifies the request
/// currently executing in JS (`0` during init/idle) so a stale timeout can
/// never interrupt an unrelated healthy request.
struct WatchdogState {
    shutdown: Arc<AtomicBool>,
    active_seq: Arc<AtomicU64>,
    active: Arc<Mutex<Option<(u64, Instant)>>>,
}

impl WatchdogState {
    fn new() -> Self {
        Self {
            shutdown: Arc::new(AtomicBool::new(false)),
            active_seq: Arc::new(AtomicU64::new(0)),
            active: Arc::new(Mutex::new(None)),
        }
    }

    /// Locks the active-request slot, recovering the guard from a poisoned
    /// mutex so watchdog state stays usable after a panic elsewhere.
    fn lock_active(&self) -> std::sync::MutexGuard<'_, Option<(u64, Instant)>> {
        match self.active.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    /// Registers `(seq, deadline)` as the executing request and clears any
    /// stale interrupt flag. Returns `false` without registering or
    /// clearing when shutdown has already begun (checked under the lock, so
    /// `shutdown_and_join` cannot slip between the check and registration):
    /// the caller must skip JS entry entirely.
    fn begin(&self, seq: u64, deadline: Instant, interrupt: &AtomicBool) -> bool {
        let mut slot = self.lock_active();
        if self.shutdown.load(Ordering::SeqCst) {
            return false;
        }
        *slot = Some((seq, deadline));
        self.active_seq.store(seq, Ordering::SeqCst);
        interrupt.store(false, Ordering::SeqCst);
        true
    }

    /// Clears the executing request, but only if it is still `seq`.
    fn end(&self, seq: u64) {
        let mut slot = self.lock_active();
        if slot.as_ref().is_some_and(|(current, _)| *current == seq) {
            *slot = None;
            self.active_seq.store(0, Ordering::SeqCst);
        }
    }
}

/// The isolated policy VM service. Shared via `Arc` across the runtime's
/// permission checks and child workers in the same policy tree.
pub(crate) struct PolicyVmService {
    tx: Mutex<Option<SyncSender<Request>>>,
    audit_tx: Mutex<Option<SyncSender<PermissionAudit>>>,
    interrupt: Arc<AtomicBool>,
    running: Arc<AtomicBool>,
    watchdog: Arc<WatchdogState>,
    next_seq: AtomicU64,
    dropped_audits: Arc<AtomicU64>,
    // Tracked for diagnostics/tests via `faulted_audit_count`; the owner
    // thread increments this counter on audit delivery faults.
    #[allow(dead_code)]
    faulted_audits: Arc<AtomicU64>,
    /// Revocations staged by `revokeSync` during policy initialization.
    /// `Some` while initialization is uncommitted: host calls validate and
    /// buffer here without mutating the shared engine. Flipped to `None`
    /// after attachment commits and the staged rules are applied, so
    /// post-init runtime `revokeSync` calls apply directly.
    staging_revocations: Arc<Mutex<Option<Vec<PermissionRule>>>>,
    thread: Mutex<Option<std::thread::JoinHandle<()>>>,
    watchdog_thread: Mutex<Option<std::thread::JoinHandle<()>>>,
}

impl PolicyVmService {
    /// Spawns the owner thread, executes the bootstrap and policy script,
    /// and completes the ready/failed handshake. On any failure the thread
    /// is interrupted and joined before returning the error.
    pub(crate) fn start(
        source: Arc<str>,
        // `Weak`, never `Arc`: the engine holds this service as a hook, so
        // a strong engine reference on the owner thread would cycle
        // (engine -> service -> thread -> engine) and leak after the
        // runtime drops. Callers upgrade on each host call and fail closed
        // when the engine is gone.
        engine: Weak<vaeljs_module_policy::permissions::PermissionEngine>,
        base: PathBuf,
    ) -> Result<Arc<Self>, String> {
        let (tx, rx) = mpsc::sync_channel::<Request>(MAX_QUEUED_DECISIONS);
        let (audit_tx, audit_rx) = mpsc::sync_channel::<PermissionAudit>(MAX_QUEUED_AUDITS);
        let (handshake_tx, handshake_rx) = mpsc::channel::<Result<(), String>>();
        let interrupt = Arc::new(AtomicBool::new(false));
        let running = Arc::new(AtomicBool::new(false));
        let watchdog = Arc::new(WatchdogState::new());
        let faulted_audits = Arc::new(AtomicU64::new(0));
        let staging_revocations: Arc<Mutex<Option<Vec<PermissionRule>>>> =
            Arc::new(Mutex::new(Some(Vec::new())));
        let thread_interrupt = Arc::clone(&interrupt);
        let thread_running = Arc::clone(&running);
        let thread_watchdog = Arc::clone(&watchdog);
        let thread_faulted = Arc::clone(&faulted_audits);
        let thread_staging = Arc::clone(&staging_revocations);
        let thread = std::thread::Builder::new()
            .name("vaeljs-policy-vm".to_owned())
            .spawn(move || {
                run_thread(
                    source,
                    rx,
                    audit_rx,
                    handshake_tx,
                    thread_interrupt,
                    thread_running,
                    thread_watchdog,
                    engine,
                    base,
                    thread_faulted,
                    thread_staging,
                );
            })
            .map_err(|error| format!("cannot spawn policy VM thread: {error}"))?;
        let service = Arc::new(Self {
            tx: Mutex::new(Some(tx)),
            audit_tx: Mutex::new(Some(audit_tx)),
            interrupt: Arc::clone(&interrupt),
            running,
            watchdog: Arc::clone(&watchdog),
            next_seq: AtomicU64::new(0),
            dropped_audits: Arc::new(AtomicU64::new(0)),
            faulted_audits,
            staging_revocations,
            thread: Mutex::new(Some(thread)),
            watchdog_thread: Mutex::new(None),
        });
        let watchdog_handle = {
            let wd_watchdog = Arc::clone(&watchdog);
            let wd_interrupt = Arc::clone(&interrupt);
            std::thread::Builder::new()
                .name("vaeljs-policy-watchdog".to_owned())
                .spawn(move || run_watchdog(wd_watchdog, wd_interrupt))
                .map_err(|error| format!("cannot spawn policy watchdog thread: {error}"))?
        };
        if let Ok(mut slot) = service.watchdog_thread.lock() {
            *slot = Some(watchdog_handle);
        }
        match handshake_rx.recv_timeout(POLICY_INIT_DEADLINE) {
            Ok(Ok(())) => Ok(service),
            Ok(Err(message)) => {
                service.shutdown_and_join();
                Err(message)
            }
            Err(RecvTimeoutError::Timeout) => {
                // Set shutdown before interrupting/joining and drop the
                // senders so neither the pre-`running` nor the post-init
                // `rx.recv()` window can deadlock: the owner checks
                // `shutdown` before running the source and before
                // entering its receive loop, and dropping `tx` wakes it.
                service.shutdown_and_join();
                Err("policy VM initialization timed out".to_owned())
            }
            Err(RecvTimeoutError::Disconnected) => {
                service.shutdown_and_join();
                Err("policy VM thread exited during initialization".to_owned())
            }
        }
    }

    fn join_thread(&self) {
        if let Ok(mut slot) = self.thread.lock()
            && let Some(handle) = slot.take()
        {
            let _ = handle.join();
        }
        if let Ok(mut slot) = self.watchdog_thread.lock()
            && let Some(handle) = slot.take()
        {
            let _ = handle.join();
        }
    }

    /// Drops both channel senders so the owner thread wakes immediately
    /// instead of blocking on a queue head that will never be served.
    fn close_channels(&self) {
        if let Ok(mut slot) = self.tx.lock() {
            *slot = None;
        }
        if let Ok(mut slot) = self.audit_tx.lock() {
            *slot = None;
        }
    }

    /// Shuts the service down without ever blocking on a queued request:
    /// sets `shutdown`, interrupts whatever is currently executing,
    /// drops the senders (waking the owner), and only then joins.
    fn shutdown_and_join(&self) {
        // Set `shutdown` and fire the interrupt while holding the active
        // lock: `WatchdogState::begin` therefore either registered before
        // shutdown (and is interrupted here) or observes `shutdown` and
        // refuses JS entry. The lock is released before joining so the
        // owner can still call `end`.
        {
            let slot = self.watchdog.lock_active();
            self.watchdog.shutdown.store(true, Ordering::SeqCst);
            let expected_seq = self.watchdog.active_seq.load(Ordering::SeqCst);
            let seq_matches = slot
                .as_ref()
                .is_none_or(|(current, _)| *current == expected_seq);
            if self.running.load(Ordering::SeqCst) && seq_matches {
                self.interrupt.store(true, Ordering::SeqCst);
            }
        }
        self.close_channels();
        self.join_thread();
    }

    /// Sets the interrupt flag only when the currently running request is
    /// `expected_seq` (or during init, tracked as seq `0`). The `active_seq`
    /// check and the flag store both happen while holding
    /// `watchdog.active.lock()`, so a preempted stale caller can never
    /// shoot down a later healthy request that began in between.
    fn interrupt_if_running(&self, expected_seq: u64) {
        let _guard = self.watchdog.lock_active();
        if !self.running.load(Ordering::SeqCst) {
            return;
        }
        if self.watchdog.active_seq.load(Ordering::SeqCst) != expected_seq {
            return;
        }
        self.interrupt.store(true, Ordering::SeqCst);
    }

    /// Number of audit records dropped because the bounded audit channel
    /// was full (or the service was disconnected).
    #[allow(dead_code)]
    pub(crate) fn dropped_audit_count(&self) -> u64 {
        self.dropped_audits.load(Ordering::SeqCst)
    }

    /// Number of audit records whose delivery faulted (exception or
    /// watchdog interruption inside an audit listener).
    #[allow(dead_code)]
    pub(crate) fn faulted_audit_count(&self) -> u64 {
        self.faulted_audits.load(Ordering::SeqCst)
    }

    /// Attaches this service to `engine` together with every revocation
    /// staged during initialization, as one atomic engine commit: the
    /// staged rules are passed directly into
    /// `try_attach_trusted_hook_and_observer_once_with_guard`, so
    /// attachment and applying them happen under a single engine state
    /// lock (on any failure nothing is attached and nothing is mutated).
    /// The staging lock is held across the attach and flipped off
    /// (`Some` -> `None`) only on success, so a concurrent runtime
    /// `revokeSync` either stages before the flip (and is included) or
    /// applies directly after it. Initialization failures never reach
    /// here: their staged rules are discarded with this service.
    fn attach_with_staged_revocations(
        &self,
        engine: &vaeljs_module_policy::permissions::PermissionEngine,
        guard: &vaeljs_module_policy::permissions::PolicyVmActivationGuard<'_>,
        hook: Arc<dyn PermissionHook>,
        observer: Arc<dyn PermissionObserver>,
        source: Arc<str>,
    ) -> Result<bool, vaeljs_module_policy::permissions::PermissionError> {
        let mut staging = match self.staging_revocations.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let staged_revocations = staging.clone().unwrap_or_default();
        let result = engine.try_attach_trusted_hook_and_observer_once_with_guard(
            guard,
            hook,
            observer,
            source,
            staged_revocations,
        );
        if result.is_ok() {
            *staging = None;
        }
        result
    }

    fn allocate_seq(&self) -> u64 {
        loop {
            let seq = self.next_seq.fetch_add(1, Ordering::SeqCst).wrapping_add(1);
            if seq != 0 {
                return seq;
            }
        }
    }

    fn request_decision(&self, event: &PermissionEvent) -> PermissionDecision {
        if self.watchdog.shutdown.load(Ordering::SeqCst) {
            return PermissionDecision::Deny { reason: None };
        }
        let seq = self.allocate_seq();
        let deadline = Instant::now() + POLICY_DECISION_DEADLINE;
        let (reply_tx, reply_rx) = mpsc::channel();
        let sender = match self.tx.lock() {
            Ok(slot) => slot.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        };
        let Some(sender) = sender else {
            return PermissionDecision::Deny { reason: None };
        };
        match sender.try_send(Request::Decide {
            seq,
            deadline,
            event: event.clone(),
            reply: reply_tx,
        }) {
            Ok(()) => {}
            Err(TrySendError::Full(_)) | Err(TrySendError::Disconnected(_)) => {
                return PermissionDecision::Deny { reason: None };
            }
        }
        match reply_rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(decision) => decision,
            Err(_) => {
                // Only interrupt if this exact request is still the one
                // executing; never shoot down a later healthy request.
                self.interrupt_if_running(seq);
                PermissionDecision::Deny { reason: None }
            }
        }
    }

    /// Best-effort audit delivery on the independent bounded channel:
    /// never waits, never blocks the caller, drops (and counts) records
    /// when full.
    fn request_observe(&self, audit: &PermissionAudit) {
        if self.watchdog.shutdown.load(Ordering::SeqCst) {
            return;
        }
        let sender = match self.audit_tx.lock() {
            Ok(slot) => slot.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        };
        let Some(sender) = sender else {
            self.dropped_audits.fetch_add(1, Ordering::SeqCst);
            return;
        };
        if sender.try_send(audit.clone()).is_err() {
            self.dropped_audits.fetch_add(1, Ordering::SeqCst);
        }
    }
}

impl PermissionHook for PolicyVmService {
    fn decide(&self, event: &PermissionEvent) -> PermissionDecision {
        self.request_decision(event)
    }
}

impl PermissionObserver for PolicyVmService {
    fn observe(&self, record: &PermissionAudit) {
        self.request_observe(record);
    }
}

impl Drop for PolicyVmService {
    fn drop(&mut self) {
        // Set shutdown, interrupt the in-flight request, and drop the
        // senders so the owner wakes immediately and exits without
        // running any queued callbacks. Never blocks on a full queue.
        self.shutdown_and_join();
    }
}

/// Activates `source` as the JS policy for `engine`, registering the
/// shared service as a hook and observer after any existing Rust hooks.
pub(crate) fn activate_policy_source(
    engine: &Arc<vaeljs_module_policy::permissions::PermissionEngine>,
    source: &Arc<str>,
) -> Result<(), String> {
    // Serialize activation on the shared engine before anything else: the
    // guard is held across the attached-source check, the spawn, policy
    // source execution (which can call `revokeSync` on this engine), and
    // attachment. A concurrent activator therefore cannot spawn or execute
    // a conflicting source until this call has attached (and is then
    // rejected by the check below without its source ever running) or has
    // failed and released the guard with nothing attached (clean rollback:
    // no reservation is left behind, so the waiter may retry).
    let _activation_guard = engine.lock_policy_vm_activation();
    // A sealed engine can never accept a policy VM: reject before spawning
    // a thread that would only be torn down again.
    if engine.is_sealed() {
        return Err(format!(
            "permission policy: {}",
            PermissionError::Sealed.message()
        ));
    }
    // One-time activation keyed on source identity: a shared engine that
    // already has this exact policy VM (cloned options, REPL resets)
    // reuses it instead of spawning a duplicate service/thread and
    // stacking duplicate hooks, while a different source is a conflict
    // and must not be silently ignored.
    if let Some(attached) = engine.attached_policy_vm_source() {
        return if attached.as_ref() == source.as_ref() {
            Ok(())
        } else {
            Err(
                "permission policy: a different permission policy source is already attached"
                    .to_owned(),
            )
        };
    }
    if engine.policy_vm_attached() {
        return Err(
            "permission policy: a permission policy VM is already attached to this engine"
                .to_owned(),
        );
    }
    let base = crate::perm_state::startup_cwd_canonical();
    let service = PolicyVmService::start(Arc::clone(source), Arc::downgrade(engine), base)?;
    let hook_service = Arc::clone(&service);
    let hook: Arc<dyn PermissionHook> = hook_service;
    let observer_service = Arc::clone(&service);
    let observer: Arc<dyn PermissionObserver> = observer_service;
    // Attachment and the revocations staged during initialization commit
    // together, atomically, under the activation guard already held
    // above: the staged rules are passed directly into the attach call,
    // so on any failure nothing is attached and nothing is mutated. A
    // failed initialization never reaches this point, so its staged
    // revocations are discarded and the engine stays unmutated.
    if let Err(error) = service.attach_with_staged_revocations(
        engine,
        &_activation_guard,
        hook,
        observer,
        Arc::clone(source),
    ) {
        service.shutdown_and_join();
        return Err(format!("permission policy: {}", error.message()));
    }
    Ok(())
}

/// Root-engine context for the policy VM's native `querySync`/`revokeSync`
/// host functions, installed as context userdata on the owner thread.
struct PolicyHostCtx {
    // `Weak` breaks the engine -> service -> owner-thread -> engine cycle:
    // upgraded per host call, and a dropped engine fails closed.
    engine: Weak<vaeljs_module_policy::permissions::PermissionEngine>,
    base: PathBuf,
    /// Initialization staging buffer shared with the service (see
    /// `PolicyVmService::staging_revocations`).
    staging_revocations: Arc<Mutex<Option<Vec<PermissionRule>>>>,
}

// `PolicyHostCtx` holds no `'js` value directly, so it is safe to store
// as context userdata (mirrors `VaelState`).
unsafe impl<'js> rquickjs::JsLifetime<'js> for PolicyHostCtx {
    type Changed<'to> = PolicyHostCtx;
}

/// Dedicated watchdog thread: sets the interrupt flag only when the still
/// active request's deadline has passed and `active_seq` still matches
/// that request, so a stale deadline can never abort a later request.
fn run_watchdog(watchdog: Arc<WatchdogState>, interrupt: Arc<AtomicBool>) {
    while !watchdog.shutdown.load(Ordering::SeqCst) {
        std::thread::sleep(Duration::from_millis(2));
        if watchdog.shutdown.load(Ordering::SeqCst) {
            break;
        }
        // Check the deadline and fire the interrupt while holding the
        // active lock, so the request cannot finish and a new one begin
        // between the check and the interrupt (cross-request shootdown).
        {
            let slot = watchdog.lock_active();
            let expired = slot.as_ref().is_some_and(|(seq, deadline)| {
                *deadline <= Instant::now() && *seq == watchdog.active_seq.load(Ordering::SeqCst)
            });
            if expired {
                interrupt.store(true, Ordering::SeqCst);
            }
        }
    }
}

/// Handles returned directly from the bootstrap IIFE and held in Rust:
/// the dispatch shims and lock are never installed on `globalThis`.
struct PolicyControl {
    dispatch: Persistent<Function<'static>>,
    audit: Persistent<Function<'static>>,
    lock: Persistent<Function<'static>>,
    bind_host: Persistent<Function<'static>>,
}

#[allow(
    clippy::too_many_arguments,
    reason = "owner thread owns its channels, watchdog state, and root-engine host context"
)]
fn run_thread(
    source: Arc<str>,
    rx: mpsc::Receiver<Request>,
    audit_rx: mpsc::Receiver<PermissionAudit>,
    handshake: mpsc::Sender<Result<(), String>>,
    interrupt: Arc<AtomicBool>,
    running: Arc<AtomicBool>,
    watchdog: Arc<WatchdogState>,
    engine: Weak<vaeljs_module_policy::permissions::PermissionEngine>,
    base: PathBuf,
    faulted_audits: Arc<AtomicU64>,
    staging_revocations: Arc<Mutex<Option<Vec<PermissionRule>>>>,
) {
    let runtime = match rquickjs::Runtime::new() {
        Ok(runtime) => runtime,
        Err(error) => {
            let _ = handshake.send(Err(format!("cannot create policy VM runtime: {error}")));
            return;
        }
    };
    runtime.set_memory_limit(POLICY_MEMORY_LIMIT_BYTES);
    runtime.set_max_stack_size(POLICY_MAX_STACK_BYTES);
    let interrupt_flag = Arc::clone(&interrupt);
    runtime.set_interrupt_handler(Some(Box::new(move || {
        interrupt_flag.load(Ordering::SeqCst)
    })));
    let context = match rquickjs::Context::full(&runtime) {
        Ok(context) => context,
        Err(error) => {
            let _ = handshake.send(Err(format!("cannot create policy VM context: {error}")));
            return;
        }
    };
    if watchdog.shutdown.load(Ordering::SeqCst) {
        return;
    }
    running.store(true, Ordering::SeqCst);
    if !watchdog.begin(0, Instant::now() + POLICY_INIT_DEADLINE, &interrupt) {
        // Shutdown raced init: never enter JS.
        running.store(false, Ordering::SeqCst);
        return;
    }
    let bootstrap =
        POLICY_BOOTSTRAP_JS.replace("__MAX_LISTENERS__", &MAX_POLICY_LISTENERS.to_string());
    let init_result: Result<PolicyControl, String> = context.with(|ctx| {
        let _ = ctx.store_userdata(PolicyHostCtx {
            engine,
            base,
            staging_revocations,
        });
        let control_value = eval_script_value(&ctx, &bootstrap)?;
        let object = control_value
            .as_object()
            .ok_or_else(|| "policy bootstrap did not return a control object".to_owned())?
            .clone();
        let read_fn = |name: &str| -> Result<Persistent<Function<'static>>, String> {
            let function: Function<'_> = object
                .get(name)
                .map_err(|_| format!("policy bootstrap control field `{name}` missing"))?;
            Ok(Persistent::save(&ctx, function))
        };
        let control = PolicyControl {
            dispatch: read_fn("dispatchJson")?,
            audit: read_fn("auditJson")?,
            lock: read_fn("lock")?,
            bind_host: read_fn("bindHost")?,
        };
        let query_fn = Function::new(ctx.clone(), policy_query_callback)
            .map_err(|error| bounded_error(&error.to_string()))?;
        let revoke_fn = Function::new(ctx.clone(), policy_revoke_callback)
            .map_err(|error| bounded_error(&error.to_string()))?;
        let bind_host = control
            .bind_host
            .clone()
            .restore(&ctx)
            .map_err(|error| bounded_error(&error.to_string()))?;
        bind_host
            .call::<_, ()>((query_fn, revoke_fn))
            .map_err(|error| bounded_error(&error.to_string()))?;
        if watchdog.shutdown.load(Ordering::SeqCst) {
            return Err("policy VM initialization interrupted".to_owned());
        }
        eval_script(&ctx, &source)?;
        let lock = control
            .lock
            .clone()
            .restore(&ctx)
            .map_err(|error| bounded_error(&error.to_string()))?;
        lock.call::<_, ()>(()).map_err(|error| {
            if ctx.has_exception() {
                let _ = ctx.catch();
            }
            bounded_error(&error.to_string())
        })?;
        Ok(control)
    });
    running.store(false, Ordering::SeqCst);
    watchdog.end(0);
    if !watchdog.shutdown.load(Ordering::SeqCst) {
        interrupt.store(false, Ordering::SeqCst);
    }
    let control = match init_result {
        Ok(control) => control,
        Err(message) => {
            let _ = handshake.send(Err(message));
            return;
        }
    };
    if watchdog.shutdown.load(Ordering::SeqCst) {
        return;
    }
    let _ = handshake.send(Ok(()));
    let mut audit_seq = 1u64.wrapping_shl(62);
    loop {
        // Never start queued work during shutdown: check before every
        // pop/dispatch so teardown cannot hang draining dead callers.
        if watchdog.shutdown.load(Ordering::SeqCst) {
            break;
        }
        match rx.recv_timeout(Duration::from_millis(1)) {
            Ok(Request::Decide {
                seq,
                deadline,
                event,
                reply,
            }) => {
                if watchdog.shutdown.load(Ordering::SeqCst) {
                    break;
                }
                if Instant::now() >= deadline {
                    // Expired while queued: skip without running JS.
                    let _ = reply.send(PermissionDecision::Deny { reason: None });
                    continue;
                }
                running.store(true, Ordering::SeqCst);
                if !watchdog.begin(seq, deadline, &interrupt) {
                    // Shutdown won the race (`begin` also owns clearing the
                    // stale interrupt flag): skip JS entry and fail closed.
                    running.store(false, Ordering::SeqCst);
                    let _ = reply.send(PermissionDecision::Deny { reason: None });
                    continue;
                }
                let json = event_json(&event, None);
                let decision = if json.len() > MAX_EVENT_JSON_BYTES {
                    PermissionDecision::Deny { reason: None }
                } else {
                    context.with(|ctx| call_dispatch_json(&ctx, &control.dispatch, &json))
                };
                running.store(false, Ordering::SeqCst);
                watchdog.end(seq);
                if !watchdog.shutdown.load(Ordering::SeqCst) {
                    interrupt.store(false, Ordering::SeqCst);
                }
                let _ = reply.send(decision);
            }
            Err(RecvTimeoutError::Timeout) => {
                // No Decide is waiting: process at most one best-effort
                // audit record, bounded by the same watchdog deadline.
                if let Ok(audit) = audit_rx.try_recv() {
                    if watchdog.shutdown.load(Ordering::SeqCst) {
                        break;
                    }
                    audit_seq = audit_seq.wrapping_add(1);
                    if audit_seq == 0 {
                        audit_seq = 1;
                    }
                    let seq = audit_seq;
                    let deadline = Instant::now() + POLICY_DECISION_DEADLINE;
                    running.store(true, Ordering::SeqCst);
                    if !watchdog.begin(seq, deadline, &interrupt) {
                        // Shutdown won the race: skip JS entry completely.
                        running.store(false, Ordering::SeqCst);
                        faulted_audits.fetch_add(1, Ordering::SeqCst);
                    } else {
                        let json = audit_json(&audit);
                        let faulted = json.len() > MAX_EVENT_JSON_BYTES
                            || context.with(|ctx| call_audit_json(&ctx, &control.audit, &json));
                        running.store(false, Ordering::SeqCst);
                        watchdog.end(seq);
                        if faulted {
                            faulted_audits.fetch_add(1, Ordering::SeqCst);
                        }
                    }
                    if !watchdog.shutdown.load(Ordering::SeqCst) {
                        interrupt.store(false, Ordering::SeqCst);
                    }
                }
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
}

fn eval_script(ctx: &Ctx<'_>, code: &str) -> Result<(), String> {
    ctx.eval::<(), _>(code).map_err(|error| {
        if ctx.has_exception() {
            let _ = ctx.catch();
        }
        format!(
            "policy script failed: {}",
            bounded_error(&error.to_string())
        )
    })
}

fn eval_script_value<'js>(ctx: &Ctx<'js>, code: &str) -> Result<Value<'js>, String> {
    ctx.eval::<Value<'_>, _>(code).map_err(|error| {
        if ctx.has_exception() {
            let _ = ctx.catch();
        }
        format!(
            "policy script failed: {}",
            bounded_error(&error.to_string())
        )
    })
}

fn bounded_error(text: &str) -> String {
    text.chars().take(200).collect()
}

/// Reads one own data property without invoking getters (mirrors the
/// guest facade decoder in `permissions_api`).
fn own_value<'js>(ctx: &Ctx<'js>, object: qjs::JSValue, name: &CStr) -> Option<Option<Value<'js>>> {
    let raw = ctx.as_raw().as_ptr();
    let atom = unsafe { qjs::JS_NewAtom(raw, name.as_ptr()) };
    if atom == qjs::JS_ATOM_NULL {
        return None;
    }
    let mut desc = MaybeUninit::<qjs::JSPropertyDescriptor>::uninit();
    let found = unsafe { qjs::JS_GetOwnProperty(raw, desc.as_mut_ptr(), object, atom) };
    unsafe { qjs::JS_FreeAtom(raw, atom) };
    if found < 0 {
        if ctx.has_exception() {
            let _ = ctx.catch();
        }
        return None;
    }
    if found == 0 {
        return Some(None);
    }
    let desc = unsafe { desc.assume_init() };
    let value = unsafe { Value::from_raw(ctx.clone(), desc.value) };
    let _getter = unsafe { Value::from_raw(ctx.clone(), desc.getter) };
    let _setter = unsafe { Value::from_raw(ctx.clone(), desc.setter) };
    if (desc.flags as u32 & qjs::JS_PROP_GETSET) != 0 {
        return None;
    }
    Some(Some(value))
}

/// Copies a JS string into a Rust `String` only when its byte length is
/// within `max_bytes` (checked before the Rust-side copy); invalid UTF-8
/// (lone surrogates) is rejected.
fn bounded_js_string(value: &Value<'_>, max_bytes: usize) -> Option<String> {
    let js_string = value.as_string()?;
    let c_string = js_string.clone().to_cstring().ok()?;
    if c_string.len() > max_bytes {
        return None;
    }
    let validated = c_string.validate().ok()?;
    Some(validated.as_str().to_owned())
}

/// Calls the Rust-held dispatch function, which invokes every matching
/// authorizer in JS and returns every raw return value as an array. Each
/// element is strictly decoded here in Rust (proxies, getters, promises,
/// inherited/extra keys all fail closed); the first non-allow vote wins.
/// Any exception or interruption fails closed.
fn call_dispatch_json(
    ctx: &Ctx<'_>,
    function: &Persistent<Function<'static>>,
    json: &str,
) -> PermissionDecision {
    let deny_none = PermissionDecision::Deny { reason: None };
    let function = match function.clone().restore(ctx) {
        Ok(function) => function,
        Err(_) => return deny_none,
    };
    let result: Result<Value<'_>, _> = function.call((json.to_owned(),));
    let value = match result {
        Ok(value) => value,
        Err(_) => {
            if ctx.has_exception() {
                let _ = ctx.catch();
            }
            return deny_none;
        }
    };
    // The bootstrap returns a null-prototype object carrying votes as own
    // data properties `0..len` plus an own `length`. Read own data
    // properties only — never `Array.prototype[index]` (a policy script
    // could install a getter there returning `true` and launder a `false`
    // veto into an allow), and never `array.values()`.
    let Some(object) = value.as_object() else {
        return deny_none;
    };
    let Some(Some(length_value)) = own_value(ctx, object.as_raw(), c"length") else {
        return deny_none;
    };
    let Some(length) = length_value
        .as_number()
        .filter(|number| number.is_finite() && number.fract() == 0.0 && *number >= 0.0)
    else {
        return deny_none;
    };
    if length > MAX_POLICY_LISTENERS as f64 {
        return deny_none;
    }
    for index in 0..length as usize {
        let Ok(key) = std::ffi::CString::new(index.to_string()) else {
            return deny_none;
        };
        let Some(Some(element)) = own_value(ctx, object.as_raw(), &key) else {
            return deny_none;
        };
        let decoded = decode_decision(ctx, &element);
        if decoded != PermissionDecision::Allow {
            return decoded;
        }
    }
    PermissionDecision::Allow
}

/// Calls the Rust-held audit function. Returns `true` when delivery
/// faulted (exception or watchdog interruption).
fn call_audit_json(ctx: &Ctx<'_>, function: &Persistent<Function<'static>>, json: &str) -> bool {
    let function = match function.clone().restore(ctx) {
        Ok(function) => function,
        Err(_) => return true,
    };
    match function.call::<_, ()>((json.to_owned(),)) {
        Ok(()) => false,
        Err(_) => {
            if ctx.has_exception() {
                let _ = ctx.catch();
            }
            true
        }
    }
}

/// Strict raw-return decoding: `true`/`{allow:true}` allows, `false` and
/// plain `{allow:false, reason?}` deny with the bounded reason, and every
/// other shape (undefined, null, numbers, strings, promises, proxies,
/// accessors, inherited or extra keys) fails closed.
fn decode_decision(ctx: &Ctx<'_>, value: &Value<'_>) -> PermissionDecision {
    let deny_none = PermissionDecision::Deny { reason: None };
    if let Some(boolean) = value.as_bool() {
        return if boolean {
            PermissionDecision::Allow
        } else {
            deny_none
        };
    }
    if value.is_promise()
        || !value.is_object()
        || value.is_array()
        || value.is_function()
        || value.is_proxy()
    {
        return deny_none;
    }
    let Some(object) = value.as_object() else {
        return deny_none;
    };
    let Ok(proto) = crate::native::get_prototype(ctx, value.as_raw()) else {
        return deny_none;
    };
    if !proto.is_null() {
        let Ok(fresh) = Object::new(ctx.clone()) else {
            return deny_none;
        };
        let Ok(plain_proto) = crate::native::get_prototype(ctx, fresh.as_raw()) else {
            return deny_none;
        };
        if proto != plain_proto {
            return deny_none;
        }
    }
    // Collect own keys as atoms (never via String conversion, which would
    // silently turn symbol keys into their description strings), bounded
    // at MAX_OWN_KEYS and rejecting symbols and duplicates outright.
    let mut keys: Vec<String> = Vec::new();
    let atoms = object.own_keys::<rquickjs::Atom<'_>>(rquickjs::Filter::new().string().symbol());
    for atom in atoms {
        let Ok(atom) = atom else {
            if ctx.has_exception() {
                let _ = ctx.catch();
            }
            return deny_none;
        };
        if keys.len() >= MAX_OWN_KEYS {
            return deny_none;
        }
        let Ok(key_value) = atom.to_value() else {
            return deny_none;
        };
        if key_value.is_symbol() || !key_value.is_string() {
            return deny_none;
        }
        let Some(text) = key_value.as_string().and_then(|s| s.to_string().ok()) else {
            return deny_none;
        };
        if text.len() > 64 || keys.contains(&text) {
            return deny_none;
        }
        keys.push(text);
    }
    if ctx.has_exception() {
        let _ = ctx.catch();
        return deny_none;
    }
    let mut allow: Option<bool> = None;
    let mut reason: Option<String> = None;
    for key in &keys {
        if !matches!(key.as_str(), "allow" | "reason") {
            return deny_none;
        }
        let Ok(c_name) = std::ffi::CString::new(key.as_str()) else {
            return deny_none;
        };
        let Some(Some(field)) = own_value(ctx, object.as_raw(), &c_name) else {
            return deny_none;
        };
        if key == "allow" {
            let Some(boolean) = field.as_bool() else {
                return deny_none;
            };
            allow = Some(boolean);
        } else {
            // Bound by byte length (<= 4 per char) before copying.
            let Some(text) = bounded_js_string(&field, MAX_REASON_CHARS * 4) else {
                return deny_none;
            };
            if text.chars().count() > MAX_REASON_CHARS {
                return deny_none;
            }
            reason = Some(text);
        }
    }
    match allow {
        Some(true) if keys.len() == 1 && reason.is_none() => PermissionDecision::Allow,
        Some(false) => PermissionDecision::Deny { reason },
        _ => deny_none,
    }
}

/// A validated query/revocation descriptor decoded from the policy
/// script's object (strict: non-proxy plain object, own data properties
/// `domain`/`verb`/`target` only, no getters, bounded length).
struct PolicyDescriptor {
    domain: PermissionDomain,
    verb: Option<Verb>,
    verb_name: Option<String>,
    target: Option<String>,
}

fn parse_policy_descriptor(ctx: &Ctx<'_>, value: &Value<'_>) -> Result<PolicyDescriptor, ()> {
    if !value.is_object() || value.is_proxy() || value.is_array() || value.is_function() {
        return Err(());
    }
    let Some(object) = value.as_object() else {
        return Err(());
    };
    let proto = crate::native::get_prototype(ctx, value.as_raw()).map_err(|_| ())?;
    if !proto.is_null() {
        let fresh = Object::new(ctx.clone()).map_err(|_| ())?;
        let plain_proto = crate::native::get_prototype(ctx, fresh.as_raw()).map_err(|_| ())?;
        if proto != plain_proto {
            return Err(());
        }
    }
    let mut keys: Vec<String> = Vec::new();
    let atoms = object.own_keys::<rquickjs::Atom<'_>>(rquickjs::Filter::new().string().symbol());
    for atom in atoms {
        let atom = atom.map_err(|_| ())?;
        if keys.len() >= MAX_OWN_KEYS {
            return Err(());
        }
        let key_value = atom.to_value().map_err(|_| ())?;
        if key_value.is_symbol() || !key_value.is_string() {
            return Err(());
        }
        let text = key_value
            .as_string()
            .and_then(|s| s.to_string().ok())
            .ok_or(())?;
        if text.len() > 64 || keys.contains(&text) {
            return Err(());
        }
        keys.push(text);
    }
    if ctx.has_exception() {
        let _ = ctx.catch();
        return Err(());
    }
    let mut domain_text: Option<String> = None;
    let mut verb_text: Option<String> = None;
    let mut target_text: Option<String> = None;
    for key in &keys {
        if !matches!(key.as_str(), "domain" | "verb" | "target") {
            return Err(());
        }
        let c_name = std::ffi::CString::new(key.as_str()).map_err(|_| ())?;
        let Some(Some(field)) = own_value(ctx, object.as_raw(), &c_name) else {
            return Err(());
        };
        if field.is_undefined() {
            if key != "domain" {
                continue;
            }
            return Err(());
        }
        let text = bounded_js_string(&field, 64 * 1024).ok_or(())?;
        match key.as_str() {
            "domain" => domain_text = Some(text),
            "verb" => verb_text = Some(text),
            _ => target_text = Some(text),
        }
    }
    let domain = PermissionDomain::parse(&domain_text.ok_or(())?).map_err(|_| ())?;
    let verb = match &verb_text {
        Some(text) => Some(domain.parse_verb(text).map_err(|_| ())?),
        None => None,
    };
    Ok(PolicyDescriptor {
        domain,
        verb,
        verb_name: verb_text,
        target: target_text,
    })
}

fn host_failure_json(kind: &str, code: &str, message: &str) -> String {
    format!(
        "{{\"ok\":false,\"kind\":{},\"code\":{},\"message\":{}}}",
        json_string(kind),
        json_string(code),
        json_string(message)
    )
}

/// Maps a permission error to the JSON failure envelope consumed by the
/// bootstrap wrapper.
fn host_error_json(error: PermissionError) -> String {
    let (kind, code) = match error {
        PermissionError::Sealed => ("Error", VAEL_PERMISSIONS_SEALED_CODE),
        PermissionError::LimitExceeded => ("Error", VAEL_PERMISSION_LIMIT_CODE),
        _ => ("TypeError", VAEL_PERMISSION_INVALID_CODE),
    };
    host_failure_json(kind, code, error.message())
}

/// Builds the JSON success envelope carrying one descriptor status.
fn host_success_json(
    parsed: &PolicyDescriptor,
    state: PermissionState,
    locked: bool,
    sealed: bool,
    revision: String,
) -> String {
    let mut status = String::from("{\"descriptor\":{\"domain\":");
    status.push_str(&json_string(parsed.domain.as_str()));
    if let Some(verb_name) = &parsed.verb_name {
        status.push_str(",\"verb\":");
        status.push_str(&json_string(verb_name));
    }
    if let Some(target) = &parsed.target {
        status.push_str(",\"target\":");
        status.push_str(&json_string(target));
    }
    status.push_str("},\"state\":");
    status.push_str(&json_string(state.as_str()));
    status.push_str(&format!(
        ",\"locked\":{},\"sealed\":{},\"revision\":{}}}",
        locked,
        sealed,
        json_string(&revision)
    ));
    format!("{{\"ok\":true,\"status\":{status}}}")
}

/// Runs one root-engine query/revoke for the policy VM and returns a JSON
/// envelope string consumed by the bootstrap wrapper.
fn policy_host_call(ctx: &Ctx<'_>, descriptor: &Value<'_>, revoke: bool) -> String {
    // Upgrade the weak engine reference; a dropped engine fails closed
    // instead of keeping the whole policy VM alive.
    let host = ctx.userdata::<PolicyHostCtx>().and_then(|guard| {
        guard.engine.upgrade().map(|engine| {
            (
                engine,
                guard.base.clone(),
                Arc::clone(&guard.staging_revocations),
            )
        })
    });
    let Some((engine, base, staging_revocations)) = host else {
        return host_failure_json(
            "TypeError",
            VAEL_PERMISSION_INVALID_CODE,
            "permission host is not bound",
        );
    };
    let parsed = match parse_policy_descriptor(ctx, descriptor) {
        Ok(parsed) => parsed,
        Err(()) => {
            return host_failure_json(
                "TypeError",
                VAEL_PERMISSION_INVALID_CODE,
                "invalid permission descriptor",
            );
        }
    };
    if revoke && engine.is_sealed() {
        return host_failure_json(
            "Error",
            VAEL_PERMISSIONS_SEALED_CODE,
            "permission revocation is sealed",
        );
    }
    if revoke {
        // During policy initialization, stage the revocation instead of
        // mutating the shared engine: validate the descriptor against the
        // engine (query + rule parse, no mutation), buffer the deny rule,
        // and report the staged (projected) status/revision. The staged
        // rules are applied atomically only after initialization succeeds
        // and attachment commits; a failed initialization discards them.
        let mut staging = match staging_revocations.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        if let Some(staged) = staging.as_mut() {
            if let Err(error) =
                engine.query(parsed.domain, parsed.verb, parsed.target.as_deref(), &base)
            {
                return host_error_json(error);
            }
            // Same expansion as `PermissionEngine::revoke`: staging
            // `env:read` also stages `env:list`.
            let verbs = expand_revocation_verbs(
                parsed.domain,
                match parsed.verb {
                    Some(verb) => vec![verb],
                    None => parsed.domain.verbs().to_vec(),
                },
            );
            let rule = match PermissionRule::parse(
                Effect::Deny,
                parsed.domain,
                &verbs,
                parsed.target.as_deref(),
                &base,
            ) {
                Ok(rule) => rule,
                Err(error) => return host_error_json(error),
            };
            if !staged.contains(&rule) {
                staged.push(rule);
            }
            // The atomic commit bumps the revision by exactly 1 for the
            // whole staged batch only when it yields effective additions
            // (already-revoked rules project no bump), so project that --
            // never `staged.len()`.
            let projected_rev = match engine.projected_revision_for_staged(staged) {
                Ok(projected_rev) => projected_rev,
                Err(error) => return host_error_json(error),
            };
            return host_success_json(
                &parsed,
                PermissionState::Denied,
                engine.is_locked(),
                engine.is_sealed(),
                projected_rev.to_string(),
            );
        }
    }
    if !revoke {
        // Init-time `querySync` reflects revocations staged so far:
        // evaluate against the staged rules as well, always reporting
        // the projected transaction revision.
        let staging = match staging_revocations.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        if let Some(staged) = staging.as_ref() {
            let staged_result = engine.query_with_staged_revocations(
                parsed.domain,
                parsed.verb,
                parsed.target.as_deref(),
                &base,
                staged,
            );
            return match staged_result {
                Ok(staged_state) => {
                    // Project the atomic transaction revision for every
                    // init-time query (newly denied or unaffected alike):
                    // the commit bumps by 1 for the whole batch only when
                    // there are effective additions (already-revoked
                    // rules project no bump), and by 0 otherwise.
                    match engine.projected_revision_for_staged(staged) {
                        Ok(projected_rev) => host_success_json(
                            &parsed,
                            staged_state,
                            engine.is_locked(),
                            engine.is_sealed(),
                            projected_rev.to_string(),
                        ),
                        Err(error) => host_error_json(error),
                    }
                }
                Err(error) => host_error_json(error),
            };
        }
    }
    let result = if revoke {
        engine.revoke_scope(parsed.domain, parsed.verb, parsed.target.as_deref(), &base)
    } else {
        engine.query(parsed.domain, parsed.verb, parsed.target.as_deref(), &base)
    };
    match result {
        Ok(state) => host_success_json(
            &parsed,
            state,
            engine.is_locked(),
            engine.is_sealed(),
            engine.revision_string(),
        ),
        Err(error) => host_error_json(error),
    }
}

fn policy_query_callback<'js>(ctx: Ctx<'js>, descriptor: Value<'js>) -> rquickjs::Result<String> {
    Ok(policy_host_call(&ctx, &descriptor, false))
}

fn policy_revoke_callback<'js>(ctx: Ctx<'js>, descriptor: Value<'js>) -> rquickjs::Result<String> {
    Ok(policy_host_call(&ctx, &descriptor, true))
}

fn json_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn json_opt_string(value: &Option<String>) -> String {
    match value {
        Some(text) => json_string(text),
        None => "null".to_owned(),
    }
}

fn file_role_name(role: vaeljs_module_policy::permissions::FileRole) -> &'static str {
    use vaeljs_module_policy::permissions::FileRole;
    match role {
        FileRole::Single => "single",
        FileRole::Source => "source",
        FileRole::Destination => "destination",
        FileRole::Staging => "staging",
        FileRole::Entry => "entry",
    }
}

fn env_store_name(store: vaeljs_module_policy::permissions::EnvStore) -> &'static str {
    use vaeljs_module_policy::permissions::EnvStore;
    match store {
        EnvStore::Process => "process",
        EnvStore::Overlay => "overlay",
        EnvStore::Worker => "worker",
        EnvStore::Virtual => "virtual",
    }
}

fn env_purpose_name(purpose: vaeljs_module_policy::permissions::EnvPurpose) -> &'static str {
    use vaeljs_module_policy::permissions::EnvPurpose;
    match purpose {
        EnvPurpose::Direct => "direct",
        EnvPurpose::Enumerate => "enumerate",
        EnvPurpose::Expand => "expand",
        EnvPurpose::Inherit => "inherit",
        EnvPurpose::Provider => "provider",
    }
}

fn transport_name(transport: vaeljs_module_policy::permissions::Transport) -> &'static str {
    use vaeljs_module_policy::permissions::Transport;
    match transport {
        Transport::Tcp => "tcp",
        Transport::Tls => "tls",
        Transport::Udp => "udp",
        Transport::Quic => "quic",
        Transport::Unix => "unix",
        Transport::Pipe => "pipe",
        Transport::Dns => "dns",
    }
}

fn image_name(image: vaeljs_module_policy::permissions::Image) -> &'static str {
    use vaeljs_module_policy::permissions::Image;
    match image {
        Image::Library => "library",
        Image::SelfImage => "self",
        Image::Raw => "raw",
    }
}

fn event_target(event: &PermissionEvent) -> String {
    use vaeljs_module_policy::permissions::{EntryKind, Image, Namespace, SysVerb};
    match &event.detail {
        PermissionDetail::Fs {
            namespace, path, ..
        } => {
            let kind = match namespace {
                Namespace::Host => "path",
                Namespace::Virtual => "vpath",
                Namespace::Npm => "npm",
            };
            format!("{kind}:{path}")
        }
        PermissionDetail::Env { key, .. } => format!("key:{key}"),
        PermissionDetail::Net {
            verb,
            host,
            port,
            ip,
            ipc_path,
            ..
        } => {
            use vaeljs_module_policy::permissions::NetVerb;
            match verb {
                NetVerb::Dns => {
                    let name = host
                        .clone()
                        .or_else(|| ip.map(|addr| addr.to_string()))
                        .unwrap_or_default();
                    format!("name:{name}")
                }
                NetVerb::Ipc => format!("ipc:{}", ipc_path.clone().unwrap_or_default()),
                _ => {
                    let host = host
                        .clone()
                        .or_else(|| ip.map(|addr| addr.to_string()))
                        .unwrap_or_default();
                    match port {
                        Some(port) => format!("host:{host}:{port}"),
                        None => format!("host:{host}"),
                    }
                }
            }
        }
        PermissionDetail::Run {
            verb,
            executable,
            pid,
            entry,
            ..
        } => {
            use vaeljs_module_policy::permissions::RunVerb;
            match verb {
                RunVerb::Kill => format!("pid:{}", pid.unwrap_or(0)),
                RunVerb::Worker => {
                    let kind = entry.map(|kind| match kind {
                        EntryKind::File => "file",
                        EntryKind::FileUrl => "file-url",
                        EntryKind::Data => "data",
                        EntryKind::Eval => "eval",
                        EntryKind::Remote => "remote",
                        EntryKind::Npm => "npm",
                    });
                    format!("entry:{}", kind.unwrap_or_default())
                }
                _ => format!("bin:{}", executable.clone().unwrap_or_default()),
            }
        }
        PermissionDetail::Ffi { image, path, .. } => match image {
            Image::Library => format!("lib:{}", path.clone().unwrap_or_default()),
            Image::SelfImage => "image:self".to_owned(),
            Image::Raw => "image:raw".to_owned(),
        },
        PermissionDetail::Native { path, .. } => format!("addon:{path}"),
        PermissionDetail::Sys {
            verb,
            resource,
            module,
            export_name,
            ..
        } => {
            if *verb == SysVerb::Host {
                format!(
                    "op:{}#{}",
                    module.clone().unwrap_or_default(),
                    export_name.clone().unwrap_or_default()
                )
            } else {
                format!("resource:{resource}")
            }
        }
    }
}

/// Serializes one event to the JSON shape consumed by the policy VM
/// bootstrap (identifiers as lossless strings, nullable fields present).
fn event_json(event: &PermissionEvent, audit: Option<&PermissionAudit>) -> String {
    use vaeljs_module_policy::permissions::Namespace;
    let verb = event.verb();
    let mut out = String::from("{");
    out.push_str(&format!("\"id\":{}", json_string(&event.id.to_string())));
    out.push_str(&format!(",\"step\":{}", event.step));
    out.push_str(&format!(
        ",\"runtimeId\":{}",
        json_string(&event.runtime_id.to_string())
    ));
    out.push_str(&format!(",\"origin\":{}", json_string(&event.origin)));
    out.push_str(&format!(",\"operation\":{}", json_string(&event.operation)));
    out.push_str(&format!(",\"mode\":{}", json_string(event.mode.as_str())));
    out.push_str(&format!(",\"phase\":{}", json_string(event.phase.as_str())));
    out.push_str(&format!(
        ",\"target\":{}",
        json_string(&event_target(event))
    ));
    out.push_str(&format!(",\"event\":{}", json_string(verb.name())));
    out.push_str(&format!(
        ",\"domain\":{}",
        json_string(verb.domain().as_str())
    ));
    out.push_str(&format!(
        ",\"verb\":{}",
        json_string(verb.name().split(':').nth(1).unwrap_or_default())
    ));
    match &event.detail {
        PermissionDetail::Fs {
            namespace,
            path,
            role,
            follow,
            via_handle,
            ..
        } => {
            let namespace_name = match namespace {
                Namespace::Host => "host",
                Namespace::Virtual => "virtual",
                Namespace::Npm => "npm",
            };
            out.push_str(&format!(",\"namespace\":{}", json_string(namespace_name)));
            out.push_str(&format!(",\"path\":{}", json_string(path)));
            out.push_str(&format!(",\"role\":{}", json_string(file_role_name(*role))));
            out.push_str(&format!(",\"follow\":{follow}"));
            out.push_str(&format!(",\"viaHandle\":{via_handle}"));
        }
        PermissionDetail::Env {
            key,
            store,
            purpose,
            ..
        } => {
            out.push_str(&format!(",\"key\":{}", json_string(key)));
            out.push_str(&format!(
                ",\"store\":{}",
                json_string(env_store_name(*store))
            ));
            out.push_str(&format!(
                ",\"purpose\":{}",
                json_string(env_purpose_name(*purpose))
            ));
        }
        PermissionDetail::Net {
            transport,
            host,
            port,
            ip,
            peer_port,
            ipc_path,
            scheme,
            method,
            rrtype,
            hop,
            attempt,
            ..
        } => {
            out.push_str(&format!(
                ",\"transport\":{}",
                json_string(transport_name(*transport))
            ));
            out.push_str(&format!(",\"host\":{}", json_opt_string(host)));
            out.push_str(&format!(
                ",\"port\":{}",
                port.map_or_else(|| "null".to_owned(), |p| p.to_string())
            ));
            out.push_str(&format!(
                ",\"ip\":{}",
                match ip {
                    Some(addr) => json_string(&addr.to_string()),
                    None => "null".to_owned(),
                }
            ));
            out.push_str(&format!(
                ",\"peerPort\":{}",
                peer_port.map_or_else(|| "null".to_owned(), |p| p.to_string())
            ));
            out.push_str(&format!(",\"ipcPath\":{}", json_opt_string(ipc_path)));
            out.push_str(&format!(",\"scheme\":{}", json_opt_string(scheme)));
            out.push_str(&format!(",\"method\":{}", json_opt_string(method)));
            out.push_str(&format!(",\"rrtype\":{}", json_opt_string(rrtype)));
            out.push_str(&format!(",\"hop\":{hop}"));
            out.push_str(&format!(",\"attempt\":{attempt}"));
        }
        PermissionDetail::Run {
            executable,
            argc,
            cwd,
            shell,
            inherited_env,
            pid,
            signal,
            entry,
            ..
        } => {
            out.push_str(&format!(",\"executable\":{}", json_opt_string(executable)));
            out.push_str(&format!(",\"argc\":{argc}"));
            out.push_str(&format!(",\"cwd\":{}", json_opt_string(cwd)));
            out.push_str(&format!(",\"shell\":{shell}"));
            out.push_str(&format!(",\"inheritedEnv\":{inherited_env}"));
            out.push_str(&format!(
                ",\"pid\":{}",
                pid.map_or_else(|| "null".to_owned(), |p| p.to_string())
            ));
            out.push_str(&format!(",\"signal\":{}", json_opt_string(signal)));
            out.push_str(&format!(
                ",\"entry\":{}",
                match entry {
                    Some(kind) => json_string(kind.as_str()),
                    None => "null".to_owned(),
                }
            ));
        }
        PermissionDetail::Ffi {
            image,
            path,
            symbol,
            ..
        } => {
            out.push_str(&format!(",\"image\":{}", json_string(image_name(*image))));
            out.push_str(&format!(",\"path\":{}", json_opt_string(path)));
            out.push_str(&format!(",\"symbol\":{}", json_opt_string(symbol)));
        }
        PermissionDetail::Native { path, .. } => {
            out.push_str(&format!(",\"path\":{}", json_string(path)));
            out.push_str(",\"abi\":\"napi\"");
        }
        PermissionDetail::Sys {
            resource,
            action,
            module,
            export_name,
            ..
        } => {
            out.push_str(&format!(",\"resource\":{}", json_string(resource)));
            out.push_str(&format!(",\"action\":{}", json_string(action)));
            out.push_str(&format!(",\"module\":{}", json_opt_string(module)));
            out.push_str(&format!(",\"exportName\":{}", json_opt_string(export_name)));
        }
    }
    if let Some(record) = audit {
        out.push_str(&format!(
            ",\"outcome\":{}",
            json_string(if record.allowed { "allow" } else { "deny" })
        ));
        let by: DecisionBy = record.by;
        out.push_str(&format!(",\"by\":{}", json_string(by.as_str())));
    }
    out.push('}');
    out
}

fn audit_json(audit: &PermissionAudit) -> String {
    event_json(&audit.event, Some(audit))
}

/// Policy-VM bootstrap: defines the registration-only `Vael.permissions`
/// facade plus the Rust-called dispatch shims. The bootstrap IIFE captures
/// every primordial it uses before any policy code runs, returns the
/// internal control object (dispatch/audit/lock/bindHost) directly to Rust
/// (nothing internal is installed on `globalThis`), never coerces raw
/// listener return values (Rust decodes every vote), and rejects
/// `{ async: true }` registrations with a `TypeError`.
const POLICY_BOOTSTRAP_JS: &str = r##"
(() => {
  const TypeErr = TypeError;
  const ErrCtor = Error;
  const ObjectCtor = Object;
  const objProto = ObjectCtor.prototype;
  const hasOwn = objProto.hasOwnProperty;
  const getProto = ObjectCtor.getPrototypeOf;
  const getOwnDesc = ObjectCtor.getOwnPropertyDescriptor;
  const ownKeysFn = Reflect.ownKeys;
  const freeze = ObjectCtor.freeze;
  const createObj = ObjectCtor.create;
  const defineProp = ObjectCtor.defineProperty;
  const rapply = Reflect.apply;
  const arrIsArray = Array.isArray;
  const arrSlice = Array.prototype.slice;
  const arrPush = Array.prototype.push;
  const arrIndexOf = Array.prototype.indexOf;
  const arrSplice = Array.prototype.splice;
  const SetCtor = Set;
  const setHas = SetCtor.prototype.has;
  const setAdd = SetCtor.prototype.add;
  const jsonParse = JSON.parse;
  const PromiseCtor = Promise;
  const promiseResolve = PromiseCtor.resolve;
  const promiseReject = PromiseCtor.reject;
  const VALID = new SetCtor([
    "*", "fs:read", "fs:list", "fs:write", "fs:remove", "fs:metadata", "fs:link", "fs:watch",
    "env:read", "env:list", "env:write", "env:remove",
    "net:dns", "net:connect", "net:listen", "net:accept", "net:send", "net:receive", "net:ipc",
    "run:spawn", "run:shell", "run:kill", "run:worker",
    "ffi:open", "ffi:symbol", "ffi:call", "ffi:callback", "ffi:memory",
    "native:load",
    "sys:read", "sys:write", "sys:control", "sys:stdin", "sys:stdout", "sys:stderr", "sys:vm", "sys:host",
  ]);
  const listeners = [];
  const tombstones = new SetCtor();
  let locked = false;
  let sealed = false;
  let hostQuery = null;
  let hostRevoke = null;
  function codedError(kind, code, message) {
    const e = kind === "TypeError" ? new TypeErr(message) : new ErrCtor(message);
    e.code = code;
    return e;
  }
  function lockedThrow() {
    throw codedError("Error", "VAEL_PERMISSIONS_LOCKED", "permission listeners are locked");
  }
  function invalid(message) {
    throw codedError("TypeError", "VAEL_PERMISSION_INVALID", message);
  }
  function isPlainObject(v) {
    if (v === null || typeof v !== "object") return false;
    const p = getProto(v);
    return p === null || p === objProto;
  }
  function readOptions(options) {
    let mode = "authorize";
    let asyncFlag = false;
    if (options === undefined) return { mode, asyncFlag };
    if (!isPlainObject(options)) invalid("invalid permission subscription options");
    const keys = ownKeysFn(options);
    for (let ki = 0; ki < keys.length; ki += 1) {
      const k = keys[ki];
      if (typeof k !== "string" || (k !== "mode" && k !== "async")) invalid("invalid permission subscription options");
      const d = getOwnDesc(options, k);
      if (!d) invalid("invalid permission subscription options");
      const valueDesc = getOwnDesc(d, "value");
      if (!valueDesc || !rapply(hasOwn, valueDesc, ["value"])) invalid("invalid permission subscription options");
      if (k === "mode") mode = valueDesc.value; else asyncFlag = valueDesc.value;
    }
    if (mode !== "authorize" && mode !== "audit") invalid("invalid permission subscription mode");
    if (typeof asyncFlag !== "boolean") invalid("invalid permission subscription async flag");
    if (asyncFlag) invalid("async permission listeners are not supported");
    return { mode, asyncFlag };
  }
  function subscribe(once, name, fn, options) {
    if (locked) lockedThrow();
    if (typeof name !== "string" || !rapply(setHas, VALID, [name])) invalid("invalid permission event name");
    if (typeof fn !== "function") invalid("permission listener must be a function");
    const { mode, asyncFlag } = readOptions(options);
    if (listeners.length >= __MAX_LISTENERS__) {
      throw codedError("Error", "VAEL_PERMISSION_LIMIT", "permission listener limit exceeded");
    }
    const entry = { name, fn, once, mode, async: asyncFlag, active: true };
    rapply(arrPush, listeners, [entry]);
    const sub = createObj(objProto);
    defineProp(sub, "active", { enumerable: true, get() { return entry.active; } });
    defineProp(sub, "dispose", {
      enumerable: true,
      value() {
        if (locked) lockedThrow();
        if (entry.active) {
          entry.active = false;
          const i = rapply(arrIndexOf, listeners, [entry]);
          if (i >= 0) rapply(arrSplice, listeners, [i, 1]);
        }
      },
    });
    return freeze(sub);
  }
  function matches(entry, info) {
    return entry.name === "*" || entry.name === info.event;
  }
  function removeEntry(entry) {
    entry.active = false;
    const i = rapply(arrIndexOf, listeners, [entry]);
    if (i >= 0) rapply(arrSplice, listeners, [i, 1]);
  }
  function dispatch(info) {
    if (rapply(setHas, tombstones, [info.event]) || rapply(setHas, tombstones, ["*"])) {
      const denied = createObj(null);
      defineProp(denied, 0, { value: false, enumerable: true, configurable: true, writable: true });
      defineProp(denied, "length", { value: 1, enumerable: false, configurable: true, writable: true });
      return denied;
    }
    const snapshot = rapply(arrSlice, listeners, []);
    // Null-prototype results object: votes are own data properties defined
    // via defineProp, so Array.prototype index getters/setters or a
    // tampered Symbol.iterator can never launder a veto. Indexed loops
    // only — never for..of (which would invoke Symbol.iterator).
    const results = createObj(null);
    let count = 0;
    for (let si = 0; si < snapshot.length; si += 1) {
      const entry = snapshot[si];
      if (!entry.active || entry.mode !== "authorize" || !matches(entry, info)) continue;
      if (entry.once) {
        removeEntry(entry);
        rapply(setAdd, tombstones, [entry.name]);
      }
      const r = entry.fn(info);
      defineProp(results, count, { value: r, enumerable: true, configurable: true, writable: true });
      count += 1;
    }
    defineProp(results, "length", { value: count, enumerable: false, configurable: true, writable: true });
    return results;
  }
  function auditDispatch(info) {
    const snapshot = rapply(arrSlice, listeners, []);
    for (let si = 0; si < snapshot.length; si += 1) {
      const entry = snapshot[si];
      if (!entry.active || entry.mode !== "audit" || !matches(entry, info)) continue;
      if (entry.once) removeEntry(entry);
      try { entry.fn(info); } catch (_) {}
    }
  }
  function hostStatus(hostFn, descriptor) {
    if (hostFn === null || hostFn === undefined) invalid("permission host functions are not bound");
    const raw = hostFn(descriptor);
    if (typeof raw !== "string") invalid("invalid permission host response");
    const env = jsonParse(raw);
    if (env === null || typeof env !== "object" || arrIsArray(env)) invalid("invalid permission host response");
    if (env.ok !== true) {
      const kind = typeof env.kind === "string" ? env.kind : "Error";
      const code = typeof env.code === "string" ? env.code : "VAEL_PERMISSION_INVALID";
      const message = typeof env.message === "string" ? env.message : "invalid permission descriptor";
      throw codedError(kind, code, message);
    }
    const status = env.status;
    if (status === null || typeof status !== "object" || arrIsArray(status)) invalid("invalid permission host response");
    if (status.descriptor !== null && typeof status.descriptor === "object") freeze(status.descriptor);
    return freeze(status);
  }
  function hostStatusAsync(hostFn, descriptor) {
    try {
      return rapply(promiseResolve, PromiseCtor, [hostStatus(hostFn, descriptor)]);
    } catch (e) {
      return rapply(promiseReject, PromiseCtor, [e]);
    }
  }
  const permissions = createObj(null);
  permissions.query = (descriptor) => hostStatusAsync(hostQuery, descriptor);
  permissions.querySync = (descriptor) => hostStatus(hostQuery, descriptor);
  permissions.status = permissions.querySync;
  permissions.revoke = (descriptor) => hostStatusAsync(hostRevoke, descriptor);
  permissions.revokeSync = (descriptor) => hostStatus(hostRevoke, descriptor);
  permissions.on = (name, fn, options) => subscribe(false, name, fn, options);
  permissions.once = (name, fn, options) => subscribe(true, name, fn, options);
  permissions.lock = () => { locked = true; };
  permissions.seal = () => { locked = true; sealed = true; };
  permissions.isLocked = () => locked;
  permissions.isSealed = () => sealed;
  freeze(permissions);
  defineProp(globalThis, "Vael", {
    value: freeze({ permissions }),
    writable: false, enumerable: false, configurable: false,
  });
  const noop = () => {};
  globalThis.console = freeze({
    log: noop, info: noop, warn: noop, error: noop, debug: noop, trace: noop,
  });
  return freeze({
    dispatchJson: (json) => dispatch(freeze(jsonParse(json))),
    auditJson: (json) => { auditDispatch(freeze(jsonParse(json))); },
    lock: () => { locked = true; },
    bindHost: (queryFn, revokeFn) => { hostQuery = queryFn; hostRevoke = revokeFn; },
  });
})();
"##;
