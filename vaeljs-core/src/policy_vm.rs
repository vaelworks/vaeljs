//! Isolated same-engine (V8) JavaScript policy VM service.
//!
//! Spawned only when a permission policy source is configured. One
//! dedicated owner thread runs a minimal `v8::OwnedIsolate` with no host
//! ops, no guest modules and no I/O. The policy script registers
//! authorizers through the policy-VM-only `Vael.permissions` facade; the
//! service is then registered on the runtime's `PermissionEngine` as a
//! [`PermissionHook`] (authorizers) and [`PermissionObserver`] (audit
//! listeners). Static rules and earlier Rust hooks are evaluated by the
//! engine first, so a JS authorizer can never override a deny. Guest code
//! runs in a different isolate and starts locked, so prototype tampering
//! in the guest has no effect here.

use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, SyncSender, TrySendError};
use std::sync::{Arc, Weak};
use std::sync::{Once, OnceLock};
use std::time::{Duration, Instant};

use deno_core::v8;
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
/// V8 heap limit for the policy isolate (32 MiB).
const POLICY_HEAP_LIMIT_BYTES: usize = 32 * 1024 * 1024;
/// Queued audit records on the independent best-effort channel.
const MAX_QUEUED_AUDITS: usize = 256;

static V8_INIT: Once = Once::new();
static V8_INIT_PANIC: OnceLock<String> = OnceLock::new();

/// Initializes the V8 platform (once) without creating an isolate, so
/// the policy owner thread spawned afterwards inherits the initialized
/// process state without prematurely claiming V8's process-global
/// read-only heap from an embedded snapshot. Only runs on the policy
/// path; the sealed allow-all fast path never touches this.
fn ensure_v8_initialized() {
    V8_INIT.call_once(|| {
        let result = std::panic::catch_unwind(|| {
            deno_core::JsRuntime::init_platform(None);
        });
        if result.is_err() {
            let _ = V8_INIT_PANIC.set("failed to initialize V8".to_owned());
        }
    });
}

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
/// never terminate an unrelated healthy request.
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

    /// Registers `(seq, deadline)` as the executing request. Returns
    /// `false` without registering when shutdown has already begun (checked
    /// under the lock, so `shutdown_and_join` cannot slip between the check
    /// and registration): the caller must skip JS entry entirely — in
    /// particular it must not cancel a pending termination.
    fn begin(&self, seq: u64, deadline: Instant) -> bool {
        let mut slot = self.lock_active();
        if self.shutdown.load(Ordering::SeqCst) {
            return false;
        }
        *slot = Some((seq, deadline));
        self.active_seq.store(seq, Ordering::SeqCst);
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
    handle_slot: Arc<Mutex<Option<v8::IsolateHandle>>>,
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
        ensure_v8_initialized();
        if let Some(message) = V8_INIT_PANIC.get() {
            return Err(message.clone());
        }
        let (tx, rx) = mpsc::sync_channel::<Request>(MAX_QUEUED_DECISIONS);
        let (audit_tx, audit_rx) = mpsc::sync_channel::<PermissionAudit>(MAX_QUEUED_AUDITS);
        let (handshake_tx, handshake_rx) = mpsc::channel::<Result<(), String>>();
        let handle_slot: Arc<Mutex<Option<v8::IsolateHandle>>> = Arc::new(Mutex::new(None));
        let running = Arc::new(AtomicBool::new(false));
        let watchdog = Arc::new(WatchdogState::new());
        let faulted_audits = Arc::new(AtomicU64::new(0));
        let staging_revocations: Arc<Mutex<Option<Vec<PermissionRule>>>> =
            Arc::new(Mutex::new(Some(Vec::new())));
        let thread_handle_slot = Arc::clone(&handle_slot);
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
                    thread_handle_slot,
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
            handle_slot: Arc::clone(&handle_slot),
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
            let wd_handle_slot = Arc::clone(&handle_slot);
            std::thread::Builder::new()
                .name("vaeljs-policy-watchdog".to_owned())
                .spawn(move || run_watchdog(wd_watchdog, wd_handle_slot))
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
                // senders so neither the pre-`running` nor the
                // post-init `rx.recv()` window can deadlock: the owner
                // checks `shutdown` before running the source and before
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
        // Set `shutdown` and fire the termination while holding the active
        // lock: `WatchdogState::begin` therefore either registered before
        // shutdown (and is terminated here) or observes `shutdown` and
        // refuses JS entry. The lock is released before joining so the
        // owner can still call `end`.
        {
            let slot = self.watchdog.lock_active();
            self.watchdog.shutdown.store(true, Ordering::SeqCst);
            let expected_seq = self.watchdog.active_seq.load(Ordering::SeqCst);
            let seq_matches = slot
                .as_ref()
                .is_none_or(|(current, _)| *current == expected_seq);
            if self.running.load(Ordering::SeqCst)
                && seq_matches
                && let Ok(handle_slot) = self.handle_slot.lock()
                && let Some(handle) = handle_slot.as_ref()
            {
                handle.terminate_execution();
            }
        }
        self.close_channels();
        self.join_thread();
    }

    /// Terminates execution only when the currently running request is
    /// `expected_seq` (or during init, tracked as seq `0`). The `active_seq`
    /// check and the termination both happen while holding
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
        if let Ok(slot) = self.handle_slot.lock()
            && let Some(handle) = slot.as_ref()
        {
            handle.terminate_execution();
        }
    }

    /// Number of audit records dropped because the bounded audit channel
    /// was full (or the service was disconnected).
    #[allow(dead_code)]
    pub(crate) fn dropped_audit_count(&self) -> u64 {
        self.dropped_audits.load(Ordering::SeqCst)
    }

    /// Number of audit records whose delivery faulted (exception or
    /// watchdog termination inside an audit listener).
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
    let base = crate::perm_state::startup_cwd_fallback();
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
/// host functions. Installed in a thread-local on the owner thread (the
/// only thread that ever invokes them) before the bootstrap runs.
struct PolicyHostCtx {
    // `Weak` breaks the engine -> service -> owner-thread -> engine cycle:
    // upgraded per host call, and a dropped engine fails closed.
    engine: Weak<vaeljs_module_policy::permissions::PermissionEngine>,
    base: PathBuf,
    /// Initialization staging buffer shared with the service (see
    /// `PolicyVmService::staging_revocations`).
    staging_revocations: Arc<Mutex<Option<Vec<PermissionRule>>>>,
}

thread_local! {
    static POLICY_HOST_CTX: RefCell<Option<Arc<PolicyHostCtx>>> = const { RefCell::new(None) };
    static POLICY_HEAP_HANDLE: RefCell<Option<v8::IsolateHandle>> = const { RefCell::new(None) };
    static POLICY_HEAP_GRACE_USED: RefCell<bool> = const { RefCell::new(false) };
}

/// V8 near-heap-limit callback for the policy isolate: terminate the
/// current script so memory exhaustion fails closed instead of aborting
/// the host process.
unsafe extern "C" fn policy_near_heap_limit_callback(
    _data: *mut std::ffi::c_void,
    current_limit: usize,
    _initial_limit: usize,
) -> usize {
    POLICY_HEAP_HANDLE.with(|slot| {
        if let Some(handle) = slot.borrow().as_ref() {
            handle.terminate_execution();
        }
    });
    // Grant one unwind grace window (mirrors the guest runtime callback):
    // returning the unchanged limit makes V8 abort the process with a
    // fatal heap-limit error instead of unwinding the terminated script.
    POLICY_HEAP_GRACE_USED.with(|used| {
        let mut used = used.borrow_mut();
        if *used {
            current_limit
        } else {
            *used = true;
            current_limit.saturating_add(4 * 1024 * 1024)
        }
    })
}

/// Dedicated watchdog thread: terminates execution only when the still
/// active request's deadline has passed and `active_seq` still matches
/// that request, so a stale deadline can never abort a later request.
fn run_watchdog(watchdog: Arc<WatchdogState>, handle_slot: Arc<Mutex<Option<v8::IsolateHandle>>>) {
    while !watchdog.shutdown.load(Ordering::SeqCst) {
        std::thread::sleep(Duration::from_millis(2));
        if watchdog.shutdown.load(Ordering::SeqCst) {
            break;
        }
        // Check the deadline and fire the termination while holding the
        // active lock, so the request cannot finish and a new one begin
        // between the check and the interrupt (cross-request shootdown).
        {
            let slot = watchdog.lock_active();
            let expired = slot.as_ref().is_some_and(|(seq, deadline)| {
                *deadline <= Instant::now() && *seq == watchdog.active_seq.load(Ordering::SeqCst)
            });
            if expired
                && let Ok(handles) = handle_slot.lock()
                && let Some(handle) = handles.as_ref()
            {
                handle.terminate_execution();
            }
        }
    }
}

/// Handles returned directly from the bootstrap IIFE and held in Rust:
/// the dispatch shims and lock are never installed on `globalThis`.
struct PolicyControl {
    dispatch: v8::Global<v8::Function>,
    audit: v8::Global<v8::Function>,
    lock: v8::Global<v8::Function>,
    bind_host: v8::Global<v8::Function>,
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
    handle_slot: Arc<Mutex<Option<v8::IsolateHandle>>>,
    running: Arc<AtomicBool>,
    watchdog: Arc<WatchdogState>,
    engine: Weak<vaeljs_module_policy::permissions::PermissionEngine>,
    base: PathBuf,
    faulted_audits: Arc<AtomicU64>,
    staging_revocations: Arc<Mutex<Option<Vec<PermissionRule>>>>,
) {
    POLICY_HOST_CTX.with(|slot| {
        *slot.borrow_mut() = Some(Arc::new(PolicyHostCtx {
            engine,
            base,
            staging_revocations,
        }));
    });
    let params = v8::CreateParams::default()
        .heap_limits(0, POLICY_HEAP_LIMIT_BYTES)
        .allow_atomics_wait(false);
    let isolate = &mut crate::runtime::with_embedded_snapshot_isolate(|| v8::Isolate::new(params));
    let heap_handle = isolate.thread_safe_handle();
    if let Ok(mut slot) = handle_slot.lock() {
        *slot = Some(heap_handle.clone());
    }
    // Policy OOM must fail closed (terminate this script), never abort
    // the host process with V8's fatal heap-limit error.
    POLICY_HEAP_HANDLE.with(|slot| *slot.borrow_mut() = Some(heap_handle.clone()));
    isolate.add_near_heap_limit_callback(policy_near_heap_limit_callback, std::ptr::null_mut());
    if watchdog.shutdown.load(Ordering::SeqCst) {
        POLICY_HOST_CTX.with(|slot| slot.borrow_mut().take());
        return;
    }
    v8::scope!(let scope, isolate);
    let context = v8::Context::new(scope, Default::default());
    let context_scope = &mut v8::ContextScope::new(scope, context);
    running.store(true, Ordering::SeqCst);
    if !watchdog.begin(0, Instant::now() + POLICY_INIT_DEADLINE) {
        // Shutdown raced init: never enter JS (and never cancel the
        // pending termination on the way out).
        running.store(false, Ordering::SeqCst);
        POLICY_HOST_CTX.with(|slot| slot.borrow_mut().take());
        return;
    }
    let bootstrap =
        POLICY_BOOTSTRAP_JS.replace("__MAX_LISTENERS__", &MAX_POLICY_LISTENERS.to_string());
    let init_result: Result<PolicyControl, String> = (|| {
        let control_value = run_script_value(context_scope, &bootstrap)?;
        let control = extract_policy_control(context_scope, control_value)?;
        bind_policy_host_fns(context_scope, &control)?;
        if watchdog.shutdown.load(Ordering::SeqCst) {
            return Err("policy VM initialization interrupted".to_owned());
        }
        run_script(context_scope, &source)?;
        call_control_fn(context_scope, &control.lock, &[])?;
        Ok(control)
    })();
    running.store(false, Ordering::SeqCst);
    watchdog.end(0);
    let control = match init_result {
        Ok(control) => control,
        Err(message) => {
            let _ = handshake.send(Err(message));
            POLICY_HOST_CTX.with(|slot| slot.borrow_mut().take());
            return;
        }
    };
    if watchdog.shutdown.load(Ordering::SeqCst) {
        POLICY_HOST_CTX.with(|slot| slot.borrow_mut().take());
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
                if !watchdog.begin(seq, deadline) {
                    // Shutdown won the race: skip JS entry completely (in
                    // particular, never cancel the pending termination)
                    // and fail closed.
                    running.store(false, Ordering::SeqCst);
                    let _ = reply.send(PermissionDecision::Deny { reason: None });
                    continue;
                }
                let json = event_json(&event, None);
                let decision = if json.len() > MAX_EVENT_JSON_BYTES {
                    PermissionDecision::Deny { reason: None }
                } else {
                    call_dispatch_json(context_scope, &control.dispatch, &json, &watchdog)
                };
                running.store(false, Ordering::SeqCst);
                watchdog.end(seq);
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
                    if !watchdog.begin(seq, deadline) {
                        // Shutdown won the race: skip JS entry completely.
                        running.store(false, Ordering::SeqCst);
                        faulted_audits.fetch_add(1, Ordering::SeqCst);
                    } else {
                        let json = audit_json(&audit);
                        let faulted = json.len() > MAX_EVENT_JSON_BYTES
                            || call_audit_json(context_scope, &control.audit, &json, &watchdog);
                        running.store(false, Ordering::SeqCst);
                        watchdog.end(seq);
                        if faulted {
                            faulted_audits.fetch_add(1, Ordering::SeqCst);
                        }
                    }
                }
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    POLICY_HOST_CTX.with(|slot| slot.borrow_mut().take());
}

/// Extracts the internal dispatch/audit/lock functions from the object
/// returned by the bootstrap IIFE (never published on `globalThis`).
fn extract_policy_control<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    value: v8::Local<'s, v8::Value>,
) -> Result<PolicyControl, String> {
    let object = v8::Local::<v8::Object>::try_from(value)
        .map_err(|_| "policy bootstrap did not return a control object".to_owned())?;
    let read_fn = |name: &str| -> Result<v8::Global<v8::Function>, String> {
        let key = v8::String::new(scope, name)
            .ok_or_else(|| "policy bootstrap control key allocation failed".to_owned())?;
        let field = object
            .get(scope, key.into())
            .ok_or_else(|| "policy bootstrap control field missing".to_owned())?;
        let function = v8::Local::<v8::Function>::try_from(field)
            .map_err(|_| "policy bootstrap control field is not a function".to_owned())?;
        Ok(v8::Global::new(scope, function))
    };
    Ok(PolicyControl {
        dispatch: read_fn("dispatchJson")?,
        audit: read_fn("auditJson")?,
        lock: read_fn("lock")?,
        bind_host: read_fn("bindHost")?,
    })
}

/// Calls the control object's `bindHost(queryFn, revokeFn)` with the
/// native root-engine host functions created here in Rust.
fn bind_policy_host_fns(
    scope: &mut v8::PinScope<'_, '_>,
    control: &PolicyControl,
) -> Result<(), String> {
    let query_fn = v8::Function::new(scope, policy_query_callback)
        .ok_or_else(|| "policy querySync host allocation failed".to_owned())?;
    let revoke_fn = v8::Function::new(scope, policy_revoke_callback)
        .ok_or_else(|| "policy revokeSync host allocation failed".to_owned())?;
    call_control_fn(
        scope,
        &control.bind_host,
        &[query_fn.into(), revoke_fn.into()],
    )
}

fn call_control_fn(
    scope: &mut v8::PinScope<'_, '_>,
    function_global: &v8::Global<v8::Function>,
    args: &[v8::Local<'_, v8::Value>],
) -> Result<(), String> {
    v8::tc_scope!(let tc, scope);
    tc.cancel_terminate_execution();
    let function = v8::Local::new(tc, function_global);
    let receiver = v8::undefined(tc).into();
    if function.call(tc, receiver, args).is_none() {
        let message = match tc.exception().and_then(|e| e.to_string(tc)) {
            Some(text) => text
                .to_rust_string_lossy(tc)
                .chars()
                .take(200)
                .collect::<String>(),
            None => "unknown error".to_owned(),
        };
        if tc.has_terminated() {
            tc.cancel_terminate_execution();
        }
        if tc.has_caught() {
            tc.reset();
        }
        return Err(format!("policy script failed: {message}"));
    }
    Ok(())
}

/// Runs one script and returns its completion value (used to capture the
/// bootstrap IIFE's returned control object into Rust-owned handles).
fn run_script_value<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    code: &str,
) -> Result<v8::Local<'s, v8::Value>, String> {
    v8::tc_scope!(let tc, scope);
    let Some(code_value) = v8::String::new(tc, code) else {
        return Err("policy script is not valid text".to_owned());
    };
    let Some(script) = v8::Script::compile(tc, code_value, None) else {
        let message = match tc.exception().and_then(|e| e.to_string(tc)) {
            Some(text) => text
                .to_rust_string_lossy(tc)
                .chars()
                .take(200)
                .collect::<String>(),
            None => "unknown error".to_owned(),
        };
        tc.reset();
        return Err(format!("policy script failed to compile: {message}"));
    };
    match script.run(tc) {
        Some(value) => Ok(value),
        None => {
            let message = match tc.exception().and_then(|e| e.to_string(tc)) {
                Some(text) => text
                    .to_rust_string_lossy(tc)
                    .chars()
                    .take(200)
                    .collect::<String>(),
                None => "unknown error".to_owned(),
            };
            if tc.has_terminated() {
                tc.cancel_terminate_execution();
            }
            tc.reset();
            Err(format!("policy script failed: {message}"))
        }
    }
}

/// Runs one script in the policy isolate. Returns `Err` on compile or
/// runtime failure (including watchdog termination).
fn run_script(scope: &mut v8::PinScope<'_, '_>, code: &str) -> Result<(), String> {
    v8::tc_scope!(let tc, scope);
    let Some(code_value) = v8::String::new(tc, code) else {
        return Err("policy script is not valid text".to_owned());
    };
    let Some(script) = v8::Script::compile(tc, code_value, None) else {
        let message = match tc.exception().and_then(|e| e.to_string(tc)) {
            Some(text) => text
                .to_rust_string_lossy(tc)
                .chars()
                .take(200)
                .collect::<String>(),
            None => "unknown error".to_owned(),
        };
        tc.reset();
        return Err(format!("policy script failed to compile: {message}"));
    };
    if script.run(tc).is_none() {
        let message = match tc.exception().and_then(|e| e.to_string(tc)) {
            Some(text) => text
                .to_rust_string_lossy(tc)
                .chars()
                .take(200)
                .collect::<String>(),
            None => "unknown error".to_owned(),
        };
        if tc.has_terminated() {
            tc.cancel_terminate_execution();
        }
        tc.reset();
        return Err(format!("policy script failed: {message}"));
    }
    Ok(())
}

/// Calls the Rust-held dispatch function, which invokes every matching
/// authorizer in JS and returns every raw return value as an array. Each
/// element is strictly decoded here in Rust (proxies, getters, promises,
/// inherited/extra keys all fail closed); the first non-allow vote wins.
/// Any exception or termination fails closed.
fn call_dispatch_json(
    scope: &mut v8::PinScope<'_, '_>,
    function_global: &v8::Global<v8::Function>,
    json: &str,
    watchdog: &WatchdogState,
) -> PermissionDecision {
    let deny_none = PermissionDecision::Deny { reason: None };
    v8::tc_scope!(let tc, scope);
    // Atomically (under the watchdog lock) refuse shutdown and clear any
    // stale termination: `shutdown_and_join` sets `shutdown` and terminates
    // under the same lock, so it either ran first (we return here without
    // cancelling its termination or entering JS) or runs after the cancel
    // (its termination then lands on the JS we are about to enter).
    {
        let _guard = watchdog.lock_active();
        if watchdog.shutdown.load(Ordering::SeqCst) {
            return deny_none;
        }
        tc.cancel_terminate_execution();
    }
    let function = v8::Local::new(tc, function_global);
    let Some(argument) = v8::String::new(tc, json) else {
        return deny_none;
    };
    let receiver = v8::undefined(tc).into();
    let result = function.call(tc, receiver, &[argument.into()]);
    let terminated = tc.has_terminated();
    let decision = match result {
        Some(value) if !terminated => {
            // The bootstrap returns a null-prototype object carrying votes
            // as own data properties `0..len` plus an own `length`. Read
            // own data properties only — never `Array.prototype[index]`
            // (a policy script could install a getter there returning
            // `true` and launder a `false` veto into an allow).
            let Ok(object) = v8::Local::<v8::Object>::try_from(value) else {
                if tc.has_terminated() {
                    tc.cancel_terminate_execution();
                }
                if tc.has_caught() {
                    tc.reset();
                }
                return deny_none;
            };
            let Some(length_value) = own_data_property_value(tc, &object, "length") else {
                if tc.has_terminated() {
                    tc.cancel_terminate_execution();
                }
                if tc.has_caught() {
                    tc.reset();
                }
                return deny_none;
            };
            let Ok(length_number) = v8::Local::<v8::Number>::try_from(length_value) else {
                return deny_none;
            };
            let length = length_number.value();
            if !length.is_finite()
                || length.fract() != 0.0
                || !(0.0..=MAX_POLICY_LISTENERS as f64).contains(&length)
            {
                if tc.has_caught() {
                    tc.reset();
                }
                return deny_none;
            }
            let mut verdict = PermissionDecision::Allow;
            for index in 0..length as usize {
                let Some(element) = own_data_property_value(tc, &object, &index.to_string()) else {
                    verdict = deny_none;
                    break;
                };
                let decoded = decode_decision(tc, element);
                if decoded != PermissionDecision::Allow {
                    verdict = decoded;
                    break;
                }
            }
            verdict
        }
        _ => deny_none,
    };
    if tc.has_terminated() {
        tc.cancel_terminate_execution();
    }
    if tc.has_caught() {
        tc.reset();
    }
    decision
}

/// Calls the Rust-held audit function. Returns `true` when delivery
/// faulted (exception or watchdog termination).
fn call_audit_json(
    scope: &mut v8::PinScope<'_, '_>,
    function_global: &v8::Global<v8::Function>,
    json: &str,
    watchdog: &WatchdogState,
) -> bool {
    v8::tc_scope!(let tc, scope);
    // Same atomic shutdown check as dispatch: refuse (without cancelling a
    // pending termination or entering JS) when shutdown already fired.
    {
        let _guard = watchdog.lock_active();
        if watchdog.shutdown.load(Ordering::SeqCst) {
            return true;
        }
        tc.cancel_terminate_execution();
    }
    let function = v8::Local::new(tc, function_global);
    let Some(argument) = v8::String::new(tc, json) else {
        return true;
    };
    let receiver = v8::undefined(tc).into();
    let result = function.call(tc, receiver, &[argument.into()]);
    let faulted = result.is_none() || tc.has_terminated() || tc.has_caught();
    if tc.has_terminated() {
        tc.cancel_terminate_execution();
    }
    if tc.has_caught() {
        tc.reset();
    }
    faulted
}

fn own_data_value<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    object: &v8::Object,
    name: &str,
) -> Option<Option<v8::Local<'s, v8::Value>>> {
    let key: v8::Local<'s, v8::Name> = v8::String::new(scope, name)?.into();
    let descriptor_value = object.get_own_property_descriptor(scope, key)?;
    if descriptor_value.is_undefined() {
        return Some(None);
    }
    let descriptor = v8::Local::<v8::Object>::try_from(descriptor_value).ok()?;
    let value_key: v8::Local<'s, v8::Name> = v8::String::new(scope, "value")?.into();
    if !descriptor.has_own_property(scope, value_key)? {
        return Some(None);
    }
    Some(descriptor.get(scope, value_key.into()))
}

/// Reads one own **data** property by name: `Some(value)` only when an own
/// data descriptor exists (accessors and missing properties yield `None`,
/// so inherited prototype getters/setters are never consulted).
fn own_data_property_value<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    object: &v8::Object,
    name: &str,
) -> Option<v8::Local<'s, v8::Value>> {
    match own_data_value(scope, object, name) {
        Some(Some(value)) => Some(value),
        _ => None,
    }
}

fn descriptor_field<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    descriptor: &v8::Object,
    name: &str,
) -> Option<Option<v8::Local<'s, v8::Value>>> {
    let key: v8::Local<'s, v8::Name> = v8::String::new(scope, name)?.into();
    match descriptor.has_own_property(scope, key) {
        Some(true) => own_data_value(scope, descriptor, name),
        _ => None,
    }
}

fn strict_string<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    value: v8::Local<'s, v8::Value>,
    max_utf8_bytes: usize,
) -> Option<String> {
    let text = v8::Local::<v8::String>::try_from(value).ok()?;
    let length = text.utf8_length(scope);
    // Reject oversized text before copying it into a Rust allocation.
    if length > max_utf8_bytes {
        return None;
    }
    let capacity = length.checked_add(4)?;
    let mut buffer: Vec<u8> = Vec::new();
    buffer.try_reserve_exact(capacity).ok()?;
    buffer.resize(capacity, 0);
    let mut processed = 0usize;
    let written = text.write_utf8_v2(
        scope,
        &mut buffer,
        v8::WriteFlags::default(),
        Some(&mut processed),
    );
    buffer.truncate(written);
    if processed != text.length() {
        return None;
    }
    String::from_utf8(buffer).ok()
}

/// Strict raw-return decoding: `true`/`{allow:true}` allows, `false` and
/// plain `{allow:false, reason?}` deny with the bounded reason, and every
/// other shape (undefined, null, numbers, strings, promises, proxies,
/// accessors, inherited or extra keys) fails closed.
fn decode_decision<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    value: v8::Local<'s, v8::Value>,
) -> PermissionDecision {
    let deny_none = PermissionDecision::Deny { reason: None };
    if let Ok(boolean) = v8::Local::<v8::Boolean>::try_from(value) {
        return if boolean.value() {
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
    let Ok(object) = v8::Local::<v8::Object>::try_from(value) else {
        return deny_none;
    };
    let Some(prototype) = object.get_prototype(scope) else {
        return deny_none;
    };
    if !prototype.is_null() {
        let fresh_prototype = v8::Object::new(scope)
            .get_prototype(scope)
            .unwrap_or_else(|| v8::null(scope).into());
        if prototype != fresh_prototype {
            return deny_none;
        }
    }
    let args = v8::GetPropertyNamesArgs {
        mode: v8::KeyCollectionMode::OwnOnly,
        property_filter: v8::PropertyFilter::ALL_PROPERTIES,
        index_filter: v8::IndexFilter::IncludeIndices,
        key_conversion: v8::KeyConversionMode::ConvertToString,
    };
    let Some(names) = object.get_own_property_names(scope, args) else {
        return deny_none;
    };
    if names.length() as usize > MAX_OWN_KEYS {
        return deny_none;
    }
    let mut allow: Option<bool> = None;
    let mut reason: Option<String> = None;
    let mut key_count = 0usize;
    for index in 0..names.length() {
        let Some(name_value) = names.get_index(scope, index) else {
            return deny_none;
        };
        if name_value.is_symbol() {
            return deny_none;
        }
        let Ok(name) = v8::Local::<v8::Name>::try_from(name_value) else {
            return deny_none;
        };
        let Some(descriptor_value) = object.get_own_property_descriptor(scope, name) else {
            return deny_none;
        };
        let Ok(descriptor) = v8::Local::<v8::Object>::try_from(descriptor_value) else {
            return deny_none;
        };
        let has_accessor = |field: Option<Option<v8::Local<'s, v8::Value>>>| matches!(field, Some(Some(value)) if !value.is_undefined());
        if has_accessor(descriptor_field(scope, &descriptor, "get"))
            || has_accessor(descriptor_field(scope, &descriptor, "set"))
        {
            return deny_none;
        }
        let Some(key) = strict_string(scope, name_value, 64) else {
            return deny_none;
        };
        if !matches!(key.as_str(), "allow" | "reason") {
            return deny_none;
        }
        key_count += 1;
        let Some(field_value) = descriptor_field(scope, &descriptor, "value").flatten() else {
            return deny_none;
        };
        if key == "allow" {
            let Ok(boolean) = v8::Local::<v8::Boolean>::try_from(field_value) else {
                return deny_none;
            };
            allow = Some(boolean.value());
        } else {
            // Bound by UTF-8 bytes (<= 4 per char) before copying.
            let Some(text) = strict_string(scope, field_value, MAX_REASON_CHARS * 4) else {
                return deny_none;
            };
            if text.chars().count() > MAX_REASON_CHARS {
                return deny_none;
            }
            reason = Some(text);
        }
    }
    match allow {
        Some(true) if key_count == 1 && reason.is_none() => PermissionDecision::Allow,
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

fn parse_policy_descriptor<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    value: v8::Local<'s, v8::Value>,
) -> Result<PolicyDescriptor, ()> {
    if !value.is_object() || value.is_proxy() || value.is_array() || value.is_function() {
        return Err(());
    }
    let object = v8::Local::<v8::Object>::try_from(value).map_err(|_| ())?;
    let Some(prototype) = object.get_prototype(scope) else {
        return Err(());
    };
    if !prototype.is_null() {
        let fresh_prototype = v8::Object::new(scope)
            .get_prototype(scope)
            .unwrap_or_else(|| v8::null(scope).into());
        if prototype != fresh_prototype {
            return Err(());
        }
    }
    let args = v8::GetPropertyNamesArgs {
        mode: v8::KeyCollectionMode::OwnOnly,
        property_filter: v8::PropertyFilter::ALL_PROPERTIES,
        index_filter: v8::IndexFilter::IncludeIndices,
        key_conversion: v8::KeyConversionMode::ConvertToString,
    };
    let Some(names) = object.get_own_property_names(scope, args) else {
        return Err(());
    };
    if names.length() as usize > MAX_OWN_KEYS {
        return Err(());
    }
    let mut domain_text: Option<String> = None;
    let mut verb_text: Option<String> = None;
    let mut target_text: Option<String> = None;
    for index in 0..names.length() {
        let Some(name_value) = names.get_index(scope, index) else {
            return Err(());
        };
        if name_value.is_symbol() {
            return Err(());
        }
        let Ok(name) = v8::Local::<v8::Name>::try_from(name_value) else {
            return Err(());
        };
        let Some(descriptor_value) = object.get_own_property_descriptor(scope, name) else {
            return Err(());
        };
        let Ok(descriptor) = v8::Local::<v8::Object>::try_from(descriptor_value) else {
            return Err(());
        };
        let has_accessor = |field: Option<Option<v8::Local<'s, v8::Value>>>| matches!(field, Some(Some(value)) if !value.is_undefined());
        if has_accessor(descriptor_field(scope, &descriptor, "get"))
            || has_accessor(descriptor_field(scope, &descriptor, "set"))
        {
            return Err(());
        }
        let key = strict_string(scope, name_value, 64).ok_or(())?;
        if !matches!(key.as_str(), "domain" | "verb" | "target") {
            return Err(());
        }
        let Some(field_value) = descriptor_field(scope, &descriptor, "value").flatten() else {
            return Err(());
        };
        if field_value.is_undefined() {
            if key != "domain" {
                continue;
            }
            return Err(());
        }
        let text = strict_string(scope, field_value, 64 * 1024).ok_or(())?;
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
fn policy_host_call<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    descriptor: v8::Local<'s, v8::Value>,
    revoke: bool,
) -> String {
    let ctx = POLICY_HOST_CTX.with(|slot| slot.borrow().clone());
    let Some(ctx) = ctx else {
        return host_failure_json(
            "TypeError",
            VAEL_PERMISSION_INVALID_CODE,
            "permission host is not bound",
        );
    };
    // Upgrade the weak engine reference; a dropped engine fails closed
    // instead of keeping the whole policy VM alive.
    let Some(engine) = ctx.engine.upgrade() else {
        return host_failure_json(
            "TypeError",
            VAEL_PERMISSION_INVALID_CODE,
            "permission host is not bound",
        );
    };
    let parsed = match parse_policy_descriptor(scope, descriptor) {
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
        let mut staging = match ctx.staging_revocations.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        if let Some(staged) = staging.as_mut() {
            if let Err(error) = engine.query(
                parsed.domain,
                parsed.verb,
                parsed.target.as_deref(),
                &ctx.base,
            ) {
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
                &ctx.base,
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
        let staging = match ctx.staging_revocations.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        if let Some(staged) = staging.as_ref() {
            let staged_result = engine.query_with_staged_revocations(
                parsed.domain,
                parsed.verb,
                parsed.target.as_deref(),
                &ctx.base,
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
        engine.revoke_scope(
            parsed.domain,
            parsed.verb,
            parsed.target.as_deref(),
            &ctx.base,
        )
    } else {
        engine.query(
            parsed.domain,
            parsed.verb,
            parsed.target.as_deref(),
            &ctx.base,
        )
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

fn policy_query_callback<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    args: v8::FunctionCallbackArguments<'s>,
    mut rv: v8::ReturnValue<'s, v8::Value>,
) {
    let descriptor = args.get(0);
    let json = policy_host_call(scope, descriptor, false);
    match v8::String::new(scope, &json) {
        Some(text) => rv.set(text.into()),
        None => rv.set_undefined(),
    }
}

fn policy_revoke_callback<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    args: v8::FunctionCallbackArguments<'s>,
    mut rv: v8::ReturnValue<'s, v8::Value>,
) {
    let descriptor = args.get(0);
    let json = policy_host_call(scope, descriptor, true);
    match v8::String::new(scope, &json) {
        Some(text) => rv.set(text.into()),
        None => rv.set_undefined(),
    }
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
