function __vaelNodeBootstrap(promiseHooks__CONFIG_PARAM__) {
    const ops = Deno.core.ops;
    const __vaelSnapFactory = globalThis.__vaelSnapNodeFactory;
    const __vaelSnapWebPlatformFn = globalThis.__vaelSnapWebPlatform;
    delete globalThis.__vaelSnapNodeFactory;
    delete globalThis.__vaelSnapWebPlatform;
    const __vaelPolicySource = __POLICY_SOURCE__;
    const blockedBuiltins = __vaelPolicySource.blockedBuiltins || [];
    const ffiEnabled = __vaelPolicySource.ffiEnabled === true;
    const __vaelFsPermissionFastPath = __vaelPolicySource.fsPermissionFastPath === true;
    delete globalThis.__vaelBlockedBuiltins;
    delete globalThis.__vaelFfiEnabled;
    delete globalThis.__vaelFsPermissionFastPath;
    const refOpPromise = Deno.core.refOpPromise;
    const unrefOpPromise = Deno.core.unrefOpPromise;
    const isSab = Deno.core.isSharedArrayBuffer;
    const fnCallBind = Function.prototype.call.bind(Function.prototype.bind);
    // Captured before user code can replace `Promise` or `Promise.reject`.
    // Timer callback failures must reject through this primitive, not the live binding.
    const __vaelBootPromise = Promise;
    const __vaelBootReject = Function.prototype.call.bind(Promise.reject);
    // No boot-captured `Promise.prototype.then` here (R4): every host
    // reaction attach goes through the species-free
    // `ops.op_node_util_attach_promise_reaction[_derived]` ops, which
    // never consult `promise.constructor[Symbol.species]`.
    // Boot-captured intrinsics for TLS option normalization (M3): the
    // helpers below must not consult tamperable live globals/prototypes.
    const __vaelHasOwn = fnCallBind(Function.prototype.call, Object.prototype.hasOwnProperty);
    const __vaelArrayIsArray = Array.isArray;
    const __vaelObjectKeys = Object.keys;
    const __vaelBootPromiseCtor = Promise;
    const __vaelBootSymbolSpecies = Symbol.species;
    const __vaelGetOwnPropertyDescriptor = Object.getOwnPropertyDescriptor;
    const __vaelBootPromiseSpeciesDescRaw = __vaelGetOwnPropertyDescriptor(__vaelBootPromiseCtor, __vaelBootSymbolSpecies);
    const __vaelBootPromiseSpeciesDesc = __vaelBootPromiseSpeciesDescRaw ? { __proto__: null, get: __vaelBootPromiseSpeciesDescRaw.get, set: undefined, enumerable: __vaelBootPromiseSpeciesDescRaw.enumerable, configurable: true } : undefined;
    const __vaelBootPromiseProtoCtorDesc = { __proto__: null, value: __vaelBootPromiseCtor, writable: true, enumerable: false, configurable: true };
    const __vaelReflectDeleteProperty = Reflect.deleteProperty;
    const __vaelBootTypeError = TypeError;
    // Normalize a live descriptor into a null-prototype copy carrying
    // only its OWN fields (boot hasOwn), so polluted Object.prototype
    // fields (value/writable/get/...) cannot break defineProperty.
    function __vaelNormalizePropertyDesc(desc) {
        if (!desc) return desc;
        const out = { __proto__: null };
        if (__vaelHasOwn(desc, "value")) __vaelBootDefineProperty(out, "value", { __proto__: null, value: desc.value, writable: true, enumerable: true, configurable: true });
        if (__vaelHasOwn(desc, "writable")) __vaelBootDefineProperty(out, "writable", { __proto__: null, value: desc.writable, writable: true, enumerable: true, configurable: true });
        if (__vaelHasOwn(desc, "get")) __vaelBootDefineProperty(out, "get", { __proto__: null, value: desc.get, writable: true, enumerable: true, configurable: true });
        if (__vaelHasOwn(desc, "set")) __vaelBootDefineProperty(out, "set", { __proto__: null, value: desc.set, writable: true, enumerable: true, configurable: true });
        if (__vaelHasOwn(desc, "enumerable")) __vaelBootDefineProperty(out, "enumerable", { __proto__: null, value: desc.enumerable, writable: true, enumerable: true, configurable: true });
        if (__vaelHasOwn(desc, "configurable")) __vaelBootDefineProperty(out, "configurable", { __proto__: null, value: desc.configurable, writable: true, enumerable: true, configurable: true });
        return out;
    }
    // The core op wrapper attaches its internal reaction synchronously
    // inside each async op call, consulting Promise[Symbol.species]
    // and Promise.prototype.constructor. Restore both boot descriptors
    // for that synchronous window (and the caller's immediately after)
    // so a poisoned species getter/subclass cannot hijack or abort
    // internal wire operations. Fail closed before thunk() when a
    // tampered descriptor is non-configurable (cannot be restored).
    function callWithBootPromiseSpecies(thunk) {
        const savedSpeciesDesc = __vaelNormalizePropertyDesc(__vaelGetOwnPropertyDescriptor(__vaelBootPromiseCtor, __vaelBootSymbolSpecies));
        const savedProtoCtorDesc = __vaelNormalizePropertyDesc(__vaelGetOwnPropertyDescriptor(__vaelBootPromiseCtor.prototype, "constructor"));
        if ((savedSpeciesDesc && savedSpeciesDesc.configurable === false) || (savedProtoCtorDesc && savedProtoCtorDesc.configurable === false)) {
            throw new __vaelBootTypeError("Promise species/constructor descriptor is not configurable");
        }
        let speciesInstalled = false;
        let ctorInstalled = false;
        try {
            if (__vaelBootPromiseSpeciesDesc) {
                __vaelBootDefineProperty(__vaelBootPromiseCtor, __vaelBootSymbolSpecies, __vaelBootPromiseSpeciesDesc);
                speciesInstalled = true;
            }
            __vaelBootDefineProperty(__vaelBootPromiseCtor.prototype, "constructor", __vaelBootPromiseProtoCtorDesc);
            ctorInstalled = true;
            return thunk();
        } finally {
            if (speciesInstalled) {
                try {
                    if (savedSpeciesDesc) __vaelBootDefineProperty(__vaelBootPromiseCtor, __vaelBootSymbolSpecies, savedSpeciesDesc);
                    else __vaelReflectDeleteProperty(__vaelBootPromiseCtor, __vaelBootSymbolSpecies);
                } catch {}
            }
            if (ctorInstalled) {
                try {
                    if (savedProtoCtorDesc) __vaelBootDefineProperty(__vaelBootPromiseCtor.prototype, "constructor", savedProtoCtorDesc);
                    else __vaelReflectDeleteProperty(__vaelBootPromiseCtor.prototype, "constructor");
                } catch {}
            }
        }
    }
    const __vaelIsView = fnCallBind(Function.prototype.call, ArrayBuffer.isView);
    const __vaelUint8Array = Uint8Array;
    const __vaelBootDefineProperty = Object.defineProperty;
    const taProto = Object.getPrototypeOf(Uint8Array.prototype);
    const getTaBuffer = fnCallBind(
        Function.prototype.call,
        Object.getOwnPropertyDescriptor(taProto, "buffer").get,
    );
    const getDvBuffer = fnCallBind(
        Function.prototype.call,
        Object.getOwnPropertyDescriptor(DataView.prototype, "buffer").get,
    );
    const __vaelTaByteOffset = fnCallBind(Function.prototype.call, Object.getOwnPropertyDescriptor(taProto, "byteOffset").get);
    const __vaelTaByteLength = fnCallBind(Function.prototype.call, Object.getOwnPropertyDescriptor(taProto, "byteLength").get);
    const __vaelDvByteOffset = fnCallBind(Function.prototype.call, Object.getOwnPropertyDescriptor(DataView.prototype, "byteOffset").get);
    const __vaelDvByteLength = fnCallBind(Function.prototype.call, Object.getOwnPropertyDescriptor(DataView.prototype, "byteLength").get);

    // R3-M1: boot-captured Map/Set/Number primordials. Timer, watcher,
    // and child-ref tracking must NEVER invoke live `.get`/`.set`/
    // `.delete`/`.add`/Number.isInteger on user-mutable prototypes.
    const mapGet = fnCallBind(Function.prototype.call, Map.prototype.get);
    const mapSet = fnCallBind(Function.prototype.call, Map.prototype.set);
    const mapDelete = fnCallBind(Function.prototype.call, Map.prototype.delete);
    const setAdd = fnCallBind(Function.prototype.call, Set.prototype.add);
    const setDelete = fnCallBind(Function.prototype.call, Set.prototype.delete);
    // R3-M2: boot-captured constructors + `Set.prototype.forEach` so
    // child-ref tracking and `childExecFileAsync` never invoke live
    // `Set`/`Number`/`Uint8Array` bindings or iterate a live Set.
    const NativeSet = Set;
    const setForEach = fnCallBind(Function.prototype.call, Set.prototype.forEach);
    const NativeUint8Array = Uint8Array;
    const NativeNumber = Number;
    const numberIsInteger = Number.isInteger;
    const getBackingBuffer = (v) => {
        try { return getTaBuffer(v); } catch {}
        try { return getDvBuffer(v); } catch {}
        return undefined;
    };

    const rejectSab = (v) => {
        if (v !== null && v !== undefined && typeof v === "object") {
            if (isSab(v)) {
                throw new TypeError("SharedArrayBuffer-backed inputs are not supported");
            }
            const buf = getBackingBuffer(v);
            if (buf !== undefined && isSab(buf)) {
                throw new TypeError("SharedArrayBuffer-backed inputs are not supported");
            }
            ops.op_node_reject_sab(v);
        }
        return v;
    };

    const activeTimers = new Map();
    async function reportTimerCallbackFailure(err) {
        let holdId = 0;
        let reported = false;
        try {
            holdId = ops.op_node_timer_create();
            const hold = ops.op_node_timer_wait(holdId, 0);
            __vaelBootReject(__vaelBootPromise, err);
            reported = true;
            await hold;
        } catch (_holdErr) {
            if (!reported) __vaelBootReject(__vaelBootPromise, err);
        } finally {
            if (holdId) ops.op_node_timer_cancel(holdId);
        }
    }
    function startTimer(delayMs, isRepeat, cb) {
        const id = ops.op_node_timer_create();
        const entry = { cancelled: false, hasRef: true, promise: null };
        try {
            mapSet(activeTimers, id, entry);
        } catch (err) {
            // R3-M1: never leak the native slot if registration fails.
            ops.op_node_timer_cancel(id);
            throw err;
        }
        (async () => {
            try {
                let waitPromise = ops.op_node_timer_wait(id, delayMs);
                entry.promise = waitPromise;
                if (!entry.hasRef) {
                    unrefOpPromise(waitPromise);
                }
                while (!entry.cancelled) {
                    const fired = await waitPromise;
                    if (!fired || entry.cancelled) {
                        break;
                    }
                    if (!isRepeat) {
                        entry.cancelled = true;
                        mapDelete(activeTimers, id);
                        ops.op_node_timer_cancel(id);
                    } else {
                        // NTIM-18: pre-schedule the next tick BEFORE invoking
                        // the callback so the period is `delayMs` (like Node
                        // and Lite), not `delayMs + callback duration`.
                        waitPromise = ops.op_node_timer_wait(id, delayMs);
                        entry.promise = waitPromise;
                        if (!entry.hasRef) {
                            unrefOpPromise(waitPromise);
                        }
                    }
                    try {
                        cb();
                    } catch (err) {
                        // The wait op has already resolved, so eventLoopHasMoreWork()
                        // can report idle before V8 queues this rejection. Hold a
                        // ref'd 0ms op across the bootstrap-captured reject so
                        // vael:test settle cannot return before the rejection is dispatched.
                        await reportTimerCallbackFailure(err);
                        // SEC-L1: reaching this bootstrap catch means the
                        // throw was UNHANDLED (timers.js handled throws go
                        // to `uncaughtException` and keep ticking per
                        // NTIM-15; a throwing listener also lands here).
                        // Stop the repeating interval cleanly instead of
                        // looping (and rejecting) forever.
                        if (isRepeat) {
                            entry.cancelled = true;
                            mapDelete(activeTimers, id);
                            ops.op_node_timer_cancel(id);
                            break;
                        }
                        if (entry.cancelled) {
                            break;
                        }
                    }
                    if (!isRepeat) {
                        break;
                    }
                }
            } finally {
                entry.cancelled = true;
                mapDelete(activeTimers, id);
                ops.op_node_timer_cancel(id);
            }
        })();
        return id;
    }
    // NTIM-05: immediates share one 0ms host wait per batch instead of a
    // Tokio timer + promise per immediate. Each immediate still owns a
    // host-table id (allocation only) for cancel/ref/unref targeting.
    const immediateQueue = [];
    let immediateDrainPromise = null;
    // SEC-H5: O(1) counters replace the per-call `immediateQueue.some(...)`
    // O(N) scans (tombstone O(N^2) DoS); the queue is compacted whenever
    // tombstones dominate so create/cancel churn stays O(1) memory.
    let refedImmediateCount = 0;
    let activeImmediateCount = 0;
    let immediateDraining = false;
    function compactImmediateQueue() {
        if (immediateQueue.length <= activeImmediateCount * 2) return;
        let write = 0;
        for (let read = 0; read < immediateQueue.length; read++) {
            const item = immediateQueue[read];
            if (!item.entry.cancelled) {
                // R3-M2: define the slot directly so a polluted
                // `Array.prototype[0]` setter cannot intercept the write.
                __vaelBootDefineProperty(immediateQueue, write, { __proto__: null, value: item, writable: true, enumerable: true, configurable: true });
                write++;
            }
        }
        immediateQueue.length = write;
    }
    function updateImmediateDrainRef() {
        if (immediateDrainPromise === null) return;
        if (refedImmediateCount > 0) {
            refOpPromise(immediateDrainPromise);
        } else {
            unrefOpPromise(immediateDrainPromise);
        }
    }
    async function drainImmediateBatch() {
        // SEC-L2: re-entry guard — a concurrent drain must never reorder
        // FIFO callbacks; the running drain picks up the remainder at
        // its tail check below.
        if (immediateDraining) return;
        immediateDraining = true;
        try {
            // R5-L1: copy into a fresh array explicitly instead of
            // `Array.prototype.splice`, which would consult
            // `Array[Symbol.species]` (guest-poisonable: a throwing
            // getter must not steal internal records or wedge the queue).
            const batch = [];
            for (let i = 0; i < immediateQueue.length; i++) {
                __vaelBootDefineProperty(batch, i, { __proto__: null, value: immediateQueue[i], writable: true, enumerable: true, configurable: true });
            }
            immediateQueue.length = 0;
            for (let i = 0; i < batch.length; i++) {
                const item = batch[i];
                if (item.entry.cancelled) {
                    continue;
                }
                item.entry.cancelled = true;
                activeImmediateCount--;
                if (item.entry.hasRef) refedImmediateCount--;
                mapDelete(activeTimers, item.id);
                ops.op_node_timer_cancel(item.id);
                try {
                    item.cb();
                } catch (err) {
                    await reportTimerCallbackFailure(err);
                }
            }
        } finally {
            immediateDraining = false;
        }
        if (immediateQueue.length > 0) {
            scheduleImmediateDrain();
        }
    }
    function scheduleImmediateDrain() {
        if (immediateDrainPromise !== null) {
            updateImmediateDrainRef();
            return;
        }
        const holdId = ops.op_node_timer_create();
        const p = ops.op_node_timer_wait(holdId, 0);
        immediateDrainPromise = p;
        // SEC-M3: shield the hold promise so a poisoned
        // `Object.prototype.then`/`constructor` cannot hijack settlement.
        __vaelBootDefineProperty(p, "constructor", { __proto__: null, value: undefined, writable: true, configurable: true });
        if (refedImmediateCount <= 0) {
            unrefOpPromise(p);
        }
        // Species-free reaction attach: `op_node_timer_wait` resolves a
        // bool and never rejects in practice; the rejection handler
        // only clears the drain hold without draining.
        ops.op_node_util_attach_promise_reaction(p, (fired) => {
            ops.op_node_timer_cancel(holdId);
            immediateDrainPromise = null;
            if (fired) {
                drainImmediateBatch();
            }
        }, () => {
            ops.op_node_timer_cancel(holdId);
            immediateDrainPromise = null;
        });
    }
    function startImmediate(cb) {
        const id = ops.op_node_timer_create();
        // R3-M2: the rollback `try` opens IMMEDIATELY after the native
        // slot allocation, so even `compactImmediateQueue()` (or the
        // drain-hold allocation at the 4096-slot cap) throwing cannot
        // leak the just-created timer slot.
        let entry = null;
        let counted = false;
        try {
            entry = { cancelled: false, hasRef: true, promise: null, queued: true };
            mapSet(activeTimers, id, entry);
            activeImmediateCount++;
            refedImmediateCount++;
            counted = true;
            __vaelBootDefineProperty(immediateQueue, immediateQueue.length, { __proto__: null, value: { id, cb, entry }, writable: true, enumerable: true, configurable: true });
            compactImmediateQueue();
            scheduleImmediateDrain();
        } catch (err) {
            // `entry` is assigned before any throwing call in the try
            // block, so it is always non-null here.
            entry.cancelled = true;
            if (counted) {
                activeImmediateCount--;
                refedImmediateCount--;
            }
            mapDelete(activeTimers, id);
            ops.op_node_timer_cancel(id);
            try { compactImmediateQueue(); } catch {}
            throw err;
        }
        return id;
    }

    function timerCancel(id) {
        const numId = typeof id === "string" ? NativeNumber(id) : id;
        if (!numberIsInteger(numId) || numId <= 0 || numId > 0x7fffffff) return;
        const entry = mapGet(activeTimers, numId);
        if (entry) {
            if (entry.queued && !entry.cancelled) {
                activeImmediateCount--;
                if (entry.hasRef) refedImmediateCount--;
            }
            entry.cancelled = true;
            mapDelete(activeTimers, numId);
        }
        ops.op_node_timer_cancel(numId);
        if (entry && entry.queued) {
            compactImmediateQueue();
        }
        updateImmediateDrainRef();
    }

    function timerRef(id) {
        const entry = mapGet(activeTimers, id);
        if (entry && !entry.cancelled) {
            if (entry.queued) {
                if (!entry.hasRef) refedImmediateCount++;
                entry.hasRef = true;
                updateImmediateDrainRef();
            } else {
                entry.hasRef = true;
                if (entry.promise !== null) {
                    refOpPromise(entry.promise);
                }
            }
        }
    }

    function timerUnref(id) {
        const entry = mapGet(activeTimers, id);
        if (entry && !entry.cancelled) {
            if (entry.queued) {
                if (entry.hasRef) refedImmediateCount--;
                entry.hasRef = false;
                updateImmediateDrainRef();
            } else {
                entry.hasRef = false;
                if (entry.promise !== null) {
                    unrefOpPromise(entry.promise);
                }
            }
        }
    }

    const activeWatchers = new Map();
    function fsWatch(targetPath, opts, onEvent) {
        const persistent = opts?.persistent !== false;
        const recursive = Boolean(opts?.recursive);
        const id = ops.op_node_fs_watch_create(targetPath, recursive);
        const entry = { closed: false, hasRef: persistent, promise: null };
        mapSet(activeWatchers, id, entry);
        (async () => {
            try {
                while (!entry.closed) {
                    const p = ops.op_node_fs_watch_poll(id);
                    entry.promise = p;
                    if (!entry.hasRef) {
                        unrefOpPromise(p);
                    }
                    let events;
                    try {
                        events = await p;
                    } catch (err) {
                        if (!entry.closed) {
                            entry.closed = true;
                            mapDelete(activeWatchers, id);
                            ops.op_node_fs_watch_close(id);
                            onEvent(undefined, undefined, err);
                        }
                        return;
                    }
                    if (events === null || events === undefined || entry.closed) {
                        return;
                    }
                    for (let i = 0; i < events.length; i++) {
                        if (entry.closed) return;
                        const ev = events[i];
                        onEvent(ev.eventType, ev.filename, undefined);
                    }
                }
            } finally {
                if (!entry.closed) {
                    entry.closed = true;
                    mapDelete(activeWatchers, id);
                    ops.op_node_fs_watch_close(id);
                }
            }
        })();
        return id;
    }

    function fsWatchClose(id) {
        const entry = mapGet(activeWatchers, id);
        if (entry) {
            entry.closed = true;
            mapDelete(activeWatchers, id);
        }
        ops.op_node_fs_watch_close(id);
    }

    function fsWatchRef(id) {
        const entry = mapGet(activeWatchers, id);
        if (entry && !entry.closed) {
            entry.hasRef = true;
            if (entry.promise !== null) refOpPromise(entry.promise);
        }
    }

    function fsWatchUnref(id) {
        const entry = mapGet(activeWatchers, id);
        if (entry && !entry.closed) {
            entry.hasRef = false;
            if (entry.promise !== null) unrefOpPromise(entry.promise);
        }
    }

    const toPemString = (val) => {
        if (typeof val === "string") return val;
        if (val !== null && typeof val === "object" && __vaelIsView(undefined, val)) {
            const bytes = rejectSab(val);
            let buffer;
            let offset;
            let length;
            try {
                buffer = getTaBuffer(bytes);
                offset = __vaelTaByteOffset(bytes);
                length = __vaelTaByteLength(bytes);
            } catch {
                buffer = getDvBuffer(bytes);
                offset = __vaelDvByteOffset(bytes);
                length = __vaelDvByteLength(bytes);
            }
            const slice = new __vaelUint8Array(buffer, offset, length);
            return ops.op_node_buffer_encode(slice, "utf8");
        }
        return val;
    };
    const toPemOrArray = (val) => {
        if (val === undefined || val === null) return undefined;
        if (__vaelArrayIsArray(val)) {
            const out = [];
            for (let i = 0; i < val.length; i++) {
                __vaelBootDefineProperty(out, i, { __proto__: null, value: toPemString(val[i]), writable: true, enumerable: true, configurable: true });
            }
            return out;
        }
        return toPemString(val);
    };
    const normalizeTlsOpts = (opts) => {
        if (!opts || typeof opts !== "object") return { __proto__: null };
        const out = { __proto__: null, ...opts };
        // Own-property lookups only, via the boot-captured hasOwn (M3): a
        // polluted Object.prototype must not inject TLS material into an
        // options bag that never carried it. Each value is read once.
        const ca = __vaelHasOwn(out, "ca") ? out.ca : undefined;
        if (ca !== undefined) out.ca = toPemOrArray(ca);
        const cert = __vaelHasOwn(out, "cert") ? out.cert : undefined;
        if (cert !== undefined) out.cert = toPemOrArray(cert);
        const key = __vaelHasOwn(out, "key") ? out.key : undefined;
        if (key !== undefined && key !== null) out.key = toPemString(key);
        // M6: Buffer certs/keys inside per-SNI contexts get the same
        // normalization (fresh copies, so scrubbing below is complete).
        const sniContexts = __vaelHasOwn(out, "sniContexts") ? out.sniContexts : undefined;
        if (__vaelArrayIsArray(sniContexts)) {
            const mappedContexts = [];
            for (let ctxIndex = 0; ctxIndex < sniContexts.length; ctxIndex++) {
                const ctx = sniContexts[ctxIndex];
                let mappedCtx = ctx;
                if (ctx && typeof ctx === "object") {
                    mappedCtx = { __proto__: null, ...ctx };
                    const ctxCert = __vaelHasOwn(mappedCtx, "cert") ? mappedCtx.cert : undefined;
                    if (ctxCert !== undefined) mappedCtx.cert = toPemOrArray(ctxCert);
                    const ctxKey = __vaelHasOwn(mappedCtx, "key") ? mappedCtx.key : undefined;
                    if (ctxKey !== undefined && ctxKey !== null) mappedCtx.key = toPemString(ctxKey);
                }
                __vaelBootDefineProperty(mappedContexts, ctxIndex, { __proto__: null, value: mappedCtx, writable: true, enumerable: true, configurable: true });
            }
            out.sniContexts = mappedContexts;
        }
        return out;
    };
    const callWithScrubbedTlsOpts = (opts, invoke) => {
        const normalized = normalizeTlsOpts(opts);
        try { return invoke(normalized); } finally {
            normalized.key = undefined;
            normalized.passphrase = undefined;
            normalized.ca = undefined;
            normalized.cert = undefined;
            normalized.sniContexts = undefined;
        }
    };
    const childRefStates = new Map();
    function childRefState(id) {
        let entry = mapGet(childRefStates, id);
        if (!entry) {
            entry = { hasRef: true, pending: new NativeSet() };
            mapSet(childRefStates, id, entry);
        }
        return entry;
    }
    function trackChildPromise(id, promise) {
        const entry = childRefState(id);
        setAdd(entry.pending, promise);
        if (!entry.hasRef) unrefOpPromise(promise);
        const drop = () => setDelete(entry.pending, promise);
        // Species-free reaction attach (R4): the caller ignores the
        // derived promise and receives the original, so the
        // fire-and-forget op is correct here - `Promise.prototype.then`
        // would consult `promise.constructor[Symbol.species]`.
        ops.op_node_util_attach_promise_reaction(promise, drop, drop);
        return promise;
    }
    function refTrackedRead(op) {
        const states = new Map();
        const get = (id) => {
            let entry = mapGet(states, id);
            if (!entry) {
                entry = { hasRef: true, pending: new NativeSet() };
                mapSet(states, id, entry);
            }
            return entry;
        };
        return {
            read(id) {
                const entry = get(id);
                const promise = op(id);
                if (!entry.hasRef) unrefOpPromise(promise);
                setAdd(entry.pending, promise);
                const drop = () => setDelete(entry.pending, promise);
                // Species-free reaction attach (R4): the caller ignores
                // the derived promise and receives the original tracked
                // read promise, so the fire-and-forget op preserves the
                // cleanup semantics without consulting
                // `Promise[Symbol.species]`.
                ops.op_node_util_attach_promise_reaction(promise, drop, drop);
                return promise;
            },
            setRef(id, refed) {
                const entry = get(id);
                entry.hasRef = refed;
                setForEach(entry.pending, (promise) => {
                    if (refed) refOpPromise(promise);
                    else unrefOpPromise(promise);
                });
            },
            clear(id) { mapDelete(states, id); },
        };
    }
    const tcpReads = refTrackedRead(ops.op_node_net_socket_read);
    const tcpAccepts = refTrackedRead(ops.op_node_net_server_accept);
    const tlsReads = refTrackedRead(ops.op_node_tls_read);
    const tlsAccepts = refTrackedRead(ops.op_node_tls_accept);

    const host = {
        isV8: true,
        promiseHooks,
        blockedBuiltins: blockedBuiltins,
        nodeTestManaged: ops.op_node_test_managed,
        nodeTestOnEntryDone: ops.op_node_test_on_entry_done,
        nodeTestRegister: ((vael, options) => (name, fn) =>
            vael.getBuiltInModule("vael:test").test(name, fn, options))(
                globalThis.Vael, { __proto__: null, [Symbol.for("vael.internal.nodeTestResult")]: true }),
        v8Heap: ops.op_node_v8_heap,
        vmCheck: ops.op_node_vm_check,
        stripTypeScriptTypes: (code, sourceUrl) => ops.op_node_module_strip_types(code, sourceUrl),
        vmRun: ops.op_node_vm_run,
        vmCompileFunction: ops.op_node_vm_compile_function,
        vmCall: ops.op_node_vm_call,
        seaIsSea: ops.op_node_sea_is_sea,
        seaGetAssetKeys: ops.op_node_sea_get_asset_keys,
        seaAssetLength: ops.op_node_sea_asset_length,
        seaGetRawAsset: (key) => {
            const asset = ops.op_node_sea_get_raw_asset(key);
            return asset.found ? asset.bytes : null;
        },
        hasQuic: __QUIC_ENABLED__,
        quicListen: __QUIC_ENABLED__ ? (options) => ops.op_node_quic_listen(options) : undefined,
        quicListenOn: __QUIC_ENABLED__ ? (id, options) => ops.op_node_quic_listen_on(id, options) : undefined,
        quicConnect: __QUIC_ENABLED__ ? (address, options) => ops.op_node_quic_connect(address, options) : undefined,
        quicConnectOn: __QUIC_ENABLED__ ? (id, address, options) => ops.op_node_quic_connect_on(id, address, options) : undefined,
        quicEvent: __QUIC_ENABLED__ ? (id) => ops.op_node_quic_event(id) : undefined,
        quicOpenStream: __QUIC_ENABLED__ ? (id, bidi) => ops.op_node_quic_open_stream(id, bidi) : undefined,
        quicWrite: __QUIC_ENABLED__ ? (id, stream, data) => ops.op_node_quic_write(id, stream, data) : undefined,
        quicEnd: __QUIC_ENABLED__ ? (id, stream) => ops.op_node_quic_end(id, stream) : undefined,
        quicRead: __QUIC_ENABLED__ ? (id, stream, max) => ops.op_node_quic_read(id, stream, max) : undefined,
        quicReset: __QUIC_ENABLED__ ? (id, stream, code) => ops.op_node_quic_reset(id, stream, code) : undefined,
        quicStopSending: __QUIC_ENABLED__ ? (id, stream, code) => ops.op_node_quic_stop_sending(id, stream, code) : undefined,
        quicSendDatagram: __QUIC_ENABLED__ ? (id, data) => ops.op_node_quic_send_datagram(id, data) : undefined,
        quicSessionClose: __QUIC_ENABLED__ ? (id, code, reason) => ops.op_node_quic_session_close(id, code, reason) : undefined,
        quicSessionDestroy: __QUIC_ENABLED__ ? (id) => ops.op_node_quic_session_destroy(id) : undefined,
        quicEndpointClose: __QUIC_ENABLED__ ? (id) => ops.op_node_quic_endpoint_close(id) : undefined,
        quicEndpointDestroy: __QUIC_ENABLED__ ? (id) => ops.op_node_quic_endpoint_destroy(id) : undefined,
        quicStats: __QUIC_ENABLED__ ? (id, session) => ops.op_node_quic_stats(id, session) : undefined,
        v8Spaces: ops.op_node_v8_spaces,
        v8Code: ops.op_node_v8_code,
        v8Writer: ops.op_node_v8_writer,
        v8Reader: (bytes, prototype) => ops.op_node_v8_reader(bytes, prototype),
        workerBroadcastMode: "value",
        workerBroadcastSubscribe: (name) => ops.op_vael_broadcast_subscribe(name),
        workerBroadcastHasRemote: (name) => ops.op_vael_broadcast_has_remote(name),
        workerBroadcastPost: (name, id, value) => ops.op_vael_broadcast_post(name, id, value),
        workerBroadcastNext: (id) => ops.op_vael_broadcast_next(id),
        workerBroadcastReceive: (id) => ops.op_vael_broadcast_receive(id),
        workerBroadcastClose: (name, id) => ops.op_vael_broadcast_close(id),
        v8Clone: ops.op_node_v8_clone,
        sqlite: ops.op_node_sqlite,
        sqliteOpen: ops.op_node_sqlite_open,
        sqliteFunction: ops.op_node_sqlite_function,
        sqliteAggregate: ops.op_node_sqlite_aggregate,
        sqliteAuthorizer: ops.op_node_sqlite_authorizer,
        sqliteBackup: ops.op_node_sqlite_backup,
        hasTimers: true,
        hasFsPromises: true,
        hasAsyncZlib: true,
        hasAsyncCrypto: true,
        refOpPromise,
        unrefOpPromise,
        pathInfo: ops.op_node_path_info,
        pathJoin: ops.op_node_path_join,
        pathResolve: ops.op_node_path_resolve,
        pathNormalize: ops.op_node_path_normalize,
        pathRelative: ops.op_node_path_relative,
        pathDirname: ops.op_node_path_dirname,
        pathBasename: ops.op_node_path_basename,
        pathExtname: ops.op_node_path_extname,
        pathParse: ops.op_node_path_parse,
        pathFormat: ops.op_node_path_format,
        pathIsAbsolute: ops.op_node_path_is_absolute,
        pathMatchesGlob: ops.op_node_path_matches_glob,
        pathToNamespacedPath: ops.op_node_path_to_namespaced_path,
        osInfo: ops.op_node_os_info,
        osType: ops.op_node_os_type,
        osMachine: ops.op_node_os_machine,
        osHomedir: ops.op_node_os_homedir,
        osTmpdir: ops.op_node_os_tmpdir,
        osHostname: ops.op_node_os_hostname,
        osAvailableParallelism: ops.op_node_os_available_parallelism,
        navigatorUserAgent: __NAVIGATOR_USER_AGENT__,
        osRelease: ops.op_node_os_release,
        osDevNull: ops.op_node_os_dev_null,
        osUserInfo: ops.op_node_os_user_info,
        osNetworkInterfaces: ops.op_node_os_network_interfaces,
        osCpus: ops.op_node_os_cpus,
        osTotalmem: ops.op_node_os_totalmem,
        osFreemem: ops.op_node_os_freemem,
        osAvailableMemory: ops.op_node_os_available_memory,
        osUptime: ops.op_node_os_uptime,
        osLoadavg: ops.op_node_os_loadavg,
        osVersion: ops.op_node_os_version,
        osGetPriority: ops.op_node_os_get_priority,
        osSetPriority: ops.op_node_os_set_priority,
        processInfo: ops.op_node_process_info,
        nativeOpen: ops.op_vael_native_open,
        processExecPath: ops.op_node_process_exec_path,
        processWriteStdout: ops.op_node_process_write_stdout,
        processWriteStderr: ops.op_node_process_write_stderr,
        processCwd: ops.op_node_process_cwd,
        processChdir: ops.op_node_process_chdir,
        processEnvGet: ops.op_node_process_env_get,
        processEnvGetOne: ops.op_node_process_env_get_one,
        processEnvGate: ops.op_node_process_env_gate,
        processEnvListGate: ops.op_node_process_env_list_gate,
        processEnvSet: ops.op_node_process_env_set,
        processEnvDelete: ops.op_node_process_env_delete,
        processEnvEntries: ops.op_node_process_env_entries,
        processHrtimeNanos: ops.op_node_process_hrtime_nanos,
        processHrtimeMs: ops.op_node_process_hrtime_millis,
        processEventLoopIdleMs: ops.op_node_process_event_loop_idle_millis,
        processEpochMs: ops.op_node_process_epoch_millis,
        processGetuid: ops.op_node_process_getuid,
        processGeteuid: ops.op_node_process_geteuid,
        processGetgid: ops.op_node_process_getgid,
        processGetegid: ops.op_node_process_getegid,
        processGetgroups: ops.op_node_process_getgroups,
        processGetExitCode: ops.op_node_process_get_exit_code,
        processSetExitCode: ops.op_node_process_set_exit_code,
        processExit: ops.op_node_process_exit,
        processHrtimeParts: ops.op_node_process_hrtime_parts,
        processEnvVersion: ops.op_node_process_env_version,
        processPpid: ops.op_node_process_ppid,
        processPid: ops.op_node_process_pid,
        processArgv: ops.op_node_process_argv,
        processArgv0: ops.op_node_process_argv0,
        processExecArgv: ops.op_node_process_exec_argv,
        processUmask: ops.op_node_process_umask,
        processKill: ops.op_node_process_kill,
        processSetuid: ops.op_node_process_setuid,
        processSetuidByName: ops.op_node_process_setuid_by_name,
        processSeteuid: ops.op_node_process_seteuid,
        processSetgid: ops.op_node_process_setgid,
        processSetgidByName: ops.op_node_process_setgid_by_name,
        processSetegid: ops.op_node_process_setegid,
        processSetgroups: ops.op_node_process_setgroups,
        processInitgroups: ops.op_node_process_initgroups,
        processResourceUsage: ops.op_node_process_resource_usage,
        processRss: ops.op_node_process_rss,
        processAbort: ops.op_node_process_abort,
        processThreadCpuUsage: ops.op_node_process_thread_cpu_usage,
        processConstrainedMemory: ops.op_node_process_constrained_memory,
        processReadStdin: ops.op_node_process_read_stdin,
        processWriteStdoutString: ops.op_node_process_write_stdout_string,
        processWriteStderrString: ops.op_node_process_write_stderr_string,
        processRegisterLifecycle: ops.op_node_process_register_lifecycle,
        processSignalSubscribe: ops.op_node_process_signal_subscribe,
        processSignalUnsubscribe: ops.op_node_process_signal_unsubscribe,
        bufferEncode: ops.op_node_buffer_encode,
        bufferEncodeUtf16: ops.op_node_buffer_encode_utf16,
        bufferCompare: ops.op_node_buffer_compare,
        bufferDecode: ops.op_node_buffer_decode,
        bufferDecodeBase64Bounded: ops.op_node_buffer_decode_base64_bounded,
        bufferByteLength: ops.op_node_buffer_byte_length,
        bufferIsUtf8: ops.op_node_buffer_is_utf8,
        bufferIsAscii: ops.op_node_buffer_is_ascii,
        urlFileToPath: ops.op_node_url_file_to_path,
        urlFileToPathBuffer: ops.op_node_url_file_to_path_buffer,
        urlPathToFile: ops.op_node_url_path_to_file,
        urlDomainToAscii: ops.op_node_url_domain_to_ascii,
        urlDomainToUnicode: ops.op_node_url_domain_to_unicode,
        fsIsNpmPath: ops.op_node_fs_is_npm_path,
        fsPermissionFastPath: __vaelFsPermissionFastPath,
        fsPermissionGate: ops.op_node_fs_permission_gate,
        fsPermissionGateFd: ops.op_node_fs_permission_gate_fd,
        fsNpmRead: ops.op_node_fs_npm_read,
        fsNpmReadAsync: ops.op_node_fs_npm_read_async,
        fsNpmStat: ops.op_node_fs_npm_stat,
        fsNpmReaddir: ops.op_node_fs_npm_readdir,
        fsReadFileSync: ops.op_node_fs_read_file_sync,
        fsWriteFileSync: ops.op_node_fs_write_file_sync,
        fsExistsSync: ops.op_node_fs_exists_sync,
        fsStatSync: ops.op_node_fs_stat_sync,
        fsStatSyncFlat: ops.op_node_fs_stat_sync_flat,
        fsStatAsyncFlat: ops.op_node_fs_stat_async_flat,
        fsReaddirNamesSync: ops.op_node_fs_readdir_names_sync,
        fsReaddirSync: ops.op_node_fs_readdir_sync,
        fsReaddirRecursiveSync: ops.op_node_fs_readdir_recursive_sync,
        fsUtimesSync: ops.op_node_fs_utimes_sync,
        fsMkdirSync: ops.op_node_fs_mkdir_sync,
        fsRmSync: ops.op_node_fs_rm_sync,
        fsUnlinkSync: ops.op_node_fs_unlink_sync,
        fsRenameSync: ops.op_node_fs_rename_sync,
        fsCopyFileSync: ops.op_node_fs_copy_file_sync,
        fsRealpathSync: ops.op_node_fs_realpath_sync,
        fsMkdtempSync: ops.op_node_fs_mkdtemp_sync,
        fsMkstempSync: ops.op_node_fs_mkstemp_sync,
        fsOpenConstants: ops.op_node_fs_open_constants,
        fsOpenSync: ops.op_node_fs_open_sync,
        fsReadSync: ops.op_node_fs_read_sync,
        fsWriteSync: ops.op_node_fs_write_sync,
        fsCloseSync: ops.op_node_fs_close_sync,
        fsFstatSync: ops.op_node_fs_fstat_sync,
        fsFsyncSync: ops.op_node_fs_fsync_sync,
        fsFtruncateSync: ops.op_node_fs_ftruncate_sync,
        fsTruncateSync: ops.op_node_fs_truncate_sync,
        fsAccessSync: ops.op_node_fs_access_sync,
        fsSymlinkSync: ops.op_node_fs_symlink_sync,
        fsReadlinkSync: ops.op_node_fs_readlink_sync,
        fsChmodSync: ops.op_node_fs_chmod_sync,
        fsCpSync: ops.op_node_fs_cp_sync,
        fsReadFileAsync: ops.op_node_fs_read_file_async,
        fsWriteFileAsync: (path, data, append, mode, flagsMask, openFlags) => ops.op_node_fs_write_file_async(path, rejectSab(data), append, mode, flagsMask, openFlags),
        fsStatAsync: ops.op_node_fs_stat_async,
        fsReaddirAsync: ops.op_node_fs_readdir_async,
        fsReaddirNamesAsync: ops.op_node_fs_readdir_names_async,
        fsReaddirRecursiveAsync: ops.op_node_fs_readdir_recursive_async,
        fsUtimesAsync: ops.op_node_fs_utimes_async,
        fsMkdirAsync: ops.op_node_fs_mkdir_async,
        fsRmAsync: ops.op_node_fs_rm_async,
        fsUnlinkAsync: ops.op_node_fs_unlink_async,
        fsRenameAsync: ops.op_node_fs_rename_async,
        fsCopyFileAsync: ops.op_node_fs_copy_file_async,
        fsRealpathAsync: ops.op_node_fs_realpath_async,
        fsMkdtempAsync: ops.op_node_fs_mkdtemp_async,
        fsMkstempAsync: ops.op_node_fs_mkstemp_async,
        fsOpenAsync: (path, flags, mode) => {
            if (typeof flags === "string") {
                return ops.op_node_fs_open_async(path, flags, null, mode);
            }
            if (typeof flags === "number") {
                return ops.op_node_fs_open_async(path, null, flags, mode);
            }
            throw new TypeError("flags must be a string or non-negative integer");
        },
        fsReadAsync: (fd, targetView, pos, bigPos) => {
            const len = ops.op_node_fs_read_target_len(rejectSab(targetView));
            const dataPromise = ops.op_node_fs_read_async(fd, len, pos, bigPos);
            // Shield BEFORE chaining (SEC-M1): a throwing
            // `Promise[Symbol.species]` / `Promise.prototype.constructor`
            // getter must not abort synchronously and leak the parked
            // read bytes.
            try { __vaelBootDefineProperty(dataPromise, "constructor", { __proto__: null, value: undefined, writable: true, configurable: true }); } catch {}
            // Species-free derived chaining (never `await`): thenable
            // assimilation would consult a polluted
            // `Object.prototype.then`, and `Promise.prototype.then`
            // would consult `Promise[Symbol.species]`. The derived op
            // returns the caller-owned promise; rethrowing in the
            // rejection handler propagates the original rejection to
            // it exactly as a bare `.then(onFulfilled)` would.
            return ops.op_node_util_attach_promise_reaction_derived(
                dataPromise,
                (resultId) => ops.op_node_fs_read_store(targetView, resultId),
                (__vaelErr) => { throw __vaelErr; },
            );
        },
        fsWriteAsync: (fd, dataView, pos, bigPos) => ops.op_node_fs_write_async(fd, rejectSab(dataView), pos, bigPos),
        fsCloseAsync: ops.op_node_fs_close_async,
        fsFstatAsync: ops.op_node_fs_fstat_async,
        fsFsyncAsync: ops.op_node_fs_fsync_async,
        fsFdatasyncAsync: ops.op_node_fs_fdatasync_async,
        fsFtruncateAsync: ops.op_node_fs_ftruncate_async,
        fsFchmodAsync: ops.op_node_fs_fchmod_async,
        fsTruncateAsync: ops.op_node_fs_truncate_async,
        fsAccessAsync: ops.op_node_fs_access_async,
        fsSymlinkAsync: ops.op_node_fs_symlink_async,
        fsReadlinkAsync: ops.op_node_fs_readlink_async,
        fsChmodAsync: ops.op_node_fs_chmod_async,
        fsCpAsync: ops.op_node_fs_cp_async,
        fsLinkSync: ops.op_node_fs_link_sync,
        fsLinkAsync: ops.op_node_fs_link_async,
        fsChownSync: ops.op_node_fs_chown_sync,
        fsChownAsync: ops.op_node_fs_chown_async,
        fsLchownSync: ops.op_node_fs_lchown_sync,
        fsLchownAsync: ops.op_node_fs_lchown_async,
        fsLchmodSync: ops.op_node_fs_lchmod_sync,
        fsLchmodAsync: ops.op_node_fs_lchmod_async,
        fsLutimesSync: ops.op_node_fs_lutimes_sync,
        fsLutimesAsync: ops.op_node_fs_lutimes_async,
        fsStatfsSync: ops.op_node_fs_statfs_sync,
        fsStatfsAsync: ops.op_node_fs_statfs_async,
        fsFdatasyncSync: ops.op_node_fs_fdatasync_sync,
        fsFchmodSync: ops.op_node_fs_fchmod_sync,
        fsFchownSync: ops.op_node_fs_fchown_sync,
        fsFchownAsync: ops.op_node_fs_fchown_async,
        fsFutimesSync: ops.op_node_fs_futimes_sync,
        fsFutimesAsync: ops.op_node_fs_futimes_async,
        fsWatch,
        fsWatchClose,
        fsWatchRef,
        fsWatchUnref,
        childSpawnSync: (cmd, args, opts) => ops.op_node_child_spawn_sync(cmd, args, opts, opts?.input),
        childSpawn: (cmd, args, opts) => ops.op_node_child_spawn(cmd, args, opts),
        childRead: (id, which) => {
            const p = ops.op_node_child_read(id, which);
            trackChildPromise(id, p);
            return p;
        },
        childStdinWrite: (id, bytes) => ops.op_node_child_stdin_write(id, rejectSab(bytes)),
        childStdinClose: (id) => ops.op_node_child_stdin_close(id),
        childWait: (id) => {
            const p = ops.op_node_child_wait(id);
            trackChildPromise(id, p);
            return p;
        },
        childKill: (id, signal) => ops.op_node_child_kill(id, signal),
        childRelease: (id) => {
            mapDelete(childRefStates, id);
            ops.op_node_child_release(id);
        },
        childRef: (id) => {
            ops.op_node_child_set_unref(id, false);
            const entry = childRefState(id);
            entry.hasRef = true;
            setForEach(entry.pending, (p) => refOpPromise(p));
        },
        childUnref: (id) => {
            // NCP-19: also detach natively so shutdown does not kill it.
            ops.op_node_child_set_unref(id, true);
            const entry = childRefState(id);
            entry.hasRef = false;
            setForEach(entry.pending, (p) => unrefOpPromise(p));
        },
        childExecFileAsync: (cmd, args, opts) => {
            const input = opts?.input;
            return (input !== undefined && input !== null)
                ? ops.op_node_child_exec_file_async(cmd, args, opts, true, rejectSab(input))
                : ops.op_node_child_exec_file_async(cmd, args, opts, false, new NativeUint8Array(0));
        },
        cryptoRandomBytes: ops.op_node_crypto_random_bytes,
        cryptoAsymmetric: ops.op_node_crypto_asymmetric,
        cryptoAsymmetricAsync: (op, opts, key, data, extra) =>
            ops.op_node_crypto_asymmetric_async(op, opts, rejectSab(key), rejectSab(data), rejectSab(extra)),
        cryptoRandomBytesAsync: ops.op_node_crypto_random_bytes_async,
        cryptoRandomUUID: ops.op_node_crypto_random_uuid,
        cryptoRandomInt: ops.op_node_crypto_random_int,
        cryptoHashCreate: ops.op_node_crypto_hash_create,
        cryptoHmacCreate: ops.op_node_crypto_hmac_create,
        cryptoHashUpdate: ops.op_node_crypto_hash_update,
        cryptoHashDigest: ops.op_node_crypto_hash_digest,
        cryptoHashClose: ops.op_node_crypto_hash_close,
        cryptoHashClone: ops.op_node_crypto_hash_clone,
        cryptoPbkdf2Sync: ops.op_node_crypto_pbkdf2_sync,
        cryptoPbkdf2Async: (pw, salt, iter, keylen, dig) =>
            ops.op_node_crypto_pbkdf2_async(dig, rejectSab(pw), rejectSab(salt), iter, keylen),
        cryptoTimingSafeEqual: ops.op_node_crypto_timing_safe_equal,
        cryptoScryptSync: ops.op_node_crypto_scrypt_sync,
        cryptoScryptAsync: (pw, salt, keylen, logN, r, p, maxmem) =>
            ops.op_node_crypto_scrypt_async(rejectSab(pw), rejectSab(salt), keylen, logN, r, p, maxmem),
        cryptoHkdfSync: ops.op_node_crypto_hkdf_sync,
        cryptoHkdfAsync: (dig, ikm, salt, info, keylen) =>
            ops.op_node_crypto_hkdf_async(dig, rejectSab(ikm), rejectSab(salt), rejectSab(info), keylen),
        cryptoCipherCreate: ops.op_node_crypto_cipher_create,
        cryptoCipherUpdate: ops.op_node_crypto_cipher_update,
        cryptoCipherFinal: ops.op_node_crypto_cipher_final,
        cryptoCipherSetPadding: ops.op_node_crypto_cipher_set_padding,
        cryptoCipherSetAad: ops.op_node_crypto_cipher_set_aad,
        cryptoCipherSetPlaintextLength: ops.op_node_crypto_cipher_set_plaintext_length,
        cryptoCipherSetTag: ops.op_node_crypto_cipher_set_tag,
        cryptoCipherAuthTag: ops.op_node_crypto_cipher_auth_tag,
        cryptoCipherClose: ops.op_node_crypto_cipher_close,
        zlibGzipSync: ops.op_node_zlib_gzip_sync,
        zlibGunzipSync: ops.op_node_zlib_gunzip_sync,
        zlibDeflateSync: ops.op_node_zlib_deflate_sync,
        zlibInflateSync: ops.op_node_zlib_inflate_sync,
        zlibDeflateRawSync: ops.op_node_zlib_deflate_raw_sync,
        zlibInflateRawSync: ops.op_node_zlib_inflate_raw_sync,
        zlibUnzipSync: ops.op_node_zlib_unzip_sync,
        zlibCrc32: ops.op_node_zlib_crc32,
        zlibGzipAsync: (b, arg, maxOut, winBits) => ops.op_node_zlib_gzip_async(rejectSab(b), arg, maxOut, winBits),
        zlibGunzipAsync: (b, arg) => ops.op_node_zlib_gunzip_async(rejectSab(b), arg),
        zlibDeflateAsync: (b, arg, maxOut, winBits, dict) => ops.op_node_zlib_deflate_async(rejectSab(b), arg, maxOut, winBits, rejectSab(dict)),
        zlibInflateAsync: (b, arg, winBits, dict) => ops.op_node_zlib_inflate_async(rejectSab(b), arg, winBits, rejectSab(dict)),
        zlibDeflateRawAsync: (b, arg, maxOut, winBits, dict) => ops.op_node_zlib_deflate_raw_async(rejectSab(b), arg, maxOut, winBits, rejectSab(dict)),
        zlibInflateRawAsync: (b, arg, winBits, dict) => ops.op_node_zlib_inflate_raw_async(rejectSab(b), arg, winBits, rejectSab(dict)),
        zlibUnzipAsync: (b, arg, winBits, dict) => ops.op_node_zlib_unzip_async(rejectSab(b), arg, winBits, rejectSab(dict)),
        zlibBrotliCompressSync: (b, quality, lgwin, maxOut) => ops.op_node_zlib_brotli_compress_sync(b, quality, lgwin, maxOut),
        zlibBrotliDecompressSync: (b, maxOut) => ops.op_node_zlib_brotli_decompress_sync(b, maxOut),
        zlibBrotliCompressAsync: (b, quality, lgwin, maxOut) => ops.op_node_zlib_brotli_compress_async(rejectSab(b), quality, lgwin, maxOut),
        zlibBrotliDecompressAsync: (b, maxOut) => ops.op_node_zlib_brotli_decompress_async(rejectSab(b), maxOut),
        zlibZstdCompressSync: (b, level, maxOut) => ops.op_node_zlib_zstd_compress_sync(b, level, maxOut),
        zlibZstdDecompressSync: (b, maxOut, windowLogMax) => ops.op_node_zlib_zstd_decompress_sync(b, maxOut, windowLogMax),
        zlibZstdCompressAsync: (b, level, maxOut) => ops.op_node_zlib_zstd_compress_async(rejectSab(b), level, maxOut),
        zlibZstdDecompressAsync: (b, maxOut, windowLogMax) => ops.op_node_zlib_zstd_decompress_async(rejectSab(b), maxOut, windowLogMax),
        zlibStreamCreate: (kind, level, quality, lgwin, maxOut, winBits, dict, strict) => ops.op_node_zlib_stream_create(kind, level, quality, lgwin, maxOut, winBits, dict, strict),
        zlibStreamWrite: (id, chunk) => ops.op_node_zlib_stream_write(id, chunk),
        zlibStreamFinish: (id) => ops.op_node_zlib_stream_finish(id),
        zlibStreamFlush: (id, kind) => ops.op_node_zlib_stream_flush(id, kind),
        zlibStreamDestroy: (id) => ops.op_node_zlib_stream_destroy(id),
        registerTimerWorkIds: (reader) => {
            try {
                const sym = Symbol.for("vael.internal.timerWorkIds");
                if (globalThis[sym] === undefined) {
                    Object.defineProperty(globalThis, sym, {
                        __proto__: null,
                        value: reader,
                        writable: false,
                        enumerable: false,
                        configurable: false,
                    });
                }
            } catch {}
        },
        timerSchedule: (delayMs, isRepeat, cb) => startTimer(delayMs, Boolean(isRepeat), cb),
        timerImmediate: (cb) => startImmediate(cb),
        timerCancel,
        timerRef,
        timerUnref,
        utilIsProxy: ops.op_node_util_is_proxy,
        utilIsPromise: ops.op_node_util_is_promise,
        utilMarkPromiseAsHandled: ops.op_node_util_mark_promise_as_handled,
        utilAttachPromiseReaction: ops.op_node_util_attach_promise_reaction,
        utilAttachPromiseReactionDerived: ops.op_node_util_attach_promise_reaction_derived,
        utilSetTraceSigInt: ops.op_node_util_set_trace_sigint,
        utilTraceSigIntPending: ops.op_node_util_trace_sigint_pending,
        utilIsAsyncFunction: ops.op_node_util_is_async_function,
        utilIsGeneratorFunction: ops.op_node_util_is_generator_function,
        utilIsGeneratorObject: ops.op_node_util_is_generator_object,
        utilIsArgumentsObject: ops.op_node_util_is_arguments_object,
        utilIsNativeError: ops.op_node_util_is_native_error,
        utilProxyTarget: ops.op_node_util_proxy_target,
        utilProxyHandler: ops.op_node_util_proxy_handler,
        utilPromiseState: ops.op_node_util_promise_state,
        utilPromiseResult: ops.op_node_util_promise_result,
        utilIsMapIterator: ops.op_node_util_is_map_iterator,
        utilIsSetIterator: ops.op_node_util_is_set_iterator,
        utilIsModuleNamespaceObject: ops.op_node_util_is_module_namespace_object,
        ttyIsatty: ops.op_node_tty_isatty,
        ttyWindowSize: ops.op_node_tty_window_size,
        ttySetRawMode: ops.op_node_tty_set_raw_mode,
        ttyRestoreAllRawModes: ops.op_node_tty_restore_all_raw_modes,
        ttyRead: ops.op_node_tty_read,
        ttyWrite: ops.op_node_tty_write,
        coreSetUnhandledPromiseRejectionHandler: (typeof Deno !== "undefined" && Deno.core && typeof Deno.core.setUnhandledPromiseRejectionHandler === "function")
            ? Deno.core.setUnhandledPromiseRejectionHandler.bind(Deno.core)
            : null,
        coreSetReportExceptionCallback: (typeof Deno !== "undefined" && Deno.core && typeof Deno.core.setReportExceptionCallback === "function")
            ? Deno.core.setReportExceptionCallback.bind(Deno.core)
            : null,
        coreReportUnhandledException: (typeof Deno !== "undefined" && Deno.core && typeof Deno.core.reportUnhandledException === "function")
            ? Deno.core.reportUnhandledException.bind(Deno.core)
            : null,
        dgramCreate: ops.op_node_dgram_create,
        dgramClose: ops.op_node_dgram_close,
        dgramIpFamily: ops.op_node_dgram_ip_family,
        dgramLookup: (id, name, ipv6) => {
            const p = callWithBootPromiseSpecies(() => ops.op_node_dgram_lookup(id, name, ipv6));
            return [p, p];
        },
        dgramBind: ops.op_node_dgram_bind,
        dgramAddress: ops.op_node_dgram_address,
        dgramConnect: ops.op_node_dgram_connect,
        dgramDisconnect: ops.op_node_dgram_disconnect,
        dgramOption: ops.op_node_dgram_option,
        dgramMembership: ops.op_node_dgram_membership,
        dgramSourceSpecificMembership: ops.op_node_dgram_source_specific_membership,
        dgramRecv: (id) => {
            const p = callWithBootPromiseSpecies(() => ops.op_node_dgram_recv(id));
            return [p, p];
        },
        // NDGRAM-04: the JS facade already snapshots payloads into a
        // fresh non-shared Uint8Array (and rejects shared buffers
        // there), so no extra `rejectSab` native round-trip is needed.
        dgramSend: (id, data, name, port) => {
            const size = ops.op_node_dgram_try_send(id, data, name, port);
            if (size >= 0) return size;
            const p = callWithBootPromiseSpecies(() => ops.op_node_dgram_send(id, data, name, port));
            return [p, p];
        },
        dgramSetRef: (p, refed) => {
            if (refed) refOpPromise(p);
            else unrefOpPromise(p);
        },
        netIsIP: ops.op_node_net_is_ip,
        netIpInSubnet: ops.op_node_net_ip_in_subnet,
        netIpInRange: ops.op_node_net_ip_in_range,
        netTcpConnect: ops.op_node_net_tcp_connect,
        netUnixConnect: ops.op_node_net_unix_connect,
        netSocketRead: tcpReads.read,
        netSocketWrite: (id, data) => ops.op_node_net_socket_write(id, rejectSab(data)),
        netSocketEnd: ops.op_node_net_socket_end,
        netSocketDestroy: (id) => {
            tcpReads.clear(id);
            ops.op_node_net_socket_destroy(id);
        },
        netSocketReset: (id) => {
            tcpReads.clear(id);
            ops.op_node_net_socket_reset(id);
        },
        netSocketSetNoDelay: ops.op_node_net_socket_set_nodelay,
        netSocketSetKeepAlive: ops.op_node_net_socket_set_keepalive,
        netSocketAddress: ops.op_node_net_socket_address,
        netSocketRef: (id) => tcpReads.setRef(id, true),
        netSocketUnref: (id) => tcpReads.setRef(id, false),
        netTcpListen: ops.op_node_net_tcp_listen,
        netUnixListen: ops.op_node_net_unix_listen,
        netServerAccept: tcpAccepts.read,
        netServerClose: (id) => {
            tcpAccepts.clear(id);
            ops.op_node_net_server_close(id);
        },
        netServerAddress: ops.op_node_net_server_address,
        netServerRef: (id) => tcpAccepts.setRef(id, true),
        netServerUnref: (id) => tcpAccepts.setRef(id, false),
        tlsRootCertificates: ops.op_node_tls_root_certificates,
        tlsConnect: (hostName, port, tlsOpts) => callWithScrubbedTlsOpts(tlsOpts, (normalized) => ops.op_node_tls_connect(hostName, port, normalized)),
        tlsUpgrade: (id, tlsOpts) => {
            const promise = callWithScrubbedTlsOpts(tlsOpts, (normalized) => ops.op_node_tls_upgrade(id, normalized));
            // Species-free reaction attach (R4): the derived promise is
            // ignored and the original upgrade promise is returned, so
            // the fire-and-forget op preserves the `tcpReads` cleanup
            // on both outcomes without consulting
            // `promise.constructor[Symbol.species]`.
            ops.op_node_util_attach_promise_reaction(promise, () => tcpReads.clear(id), () => {
                if (!ops.op_node_net_socket_address(id)) tcpReads.clear(id);
            });
            return promise;
        },
        tlsListen: (bindHost, port, backlog, tlsOpts) => callWithScrubbedTlsOpts(tlsOpts, (normalized) => ops.op_node_tls_listen(bindHost, port, backlog, normalized)),
        tlsAccept: tlsAccepts.read,
        tlsRead: tlsReads.read,
        tlsSocketSetRef: tlsReads.setRef,
        tlsServerSetRef: tlsAccepts.setRef,
        tlsWrite: (id, data) => ops.op_node_tls_write(id, rejectSab(data)),
        tlsEnd: ops.op_node_tls_end,
        tlsClose: (id) => {
            tlsReads.clear(id);
            ops.op_node_tls_close(id);
        },
        tlsServerClose: (id) => {
            tlsAccepts.clear(id);
            ops.op_node_tls_server_close(id);
        },
        tlsGetAuthorized: ops.op_node_tls_get_authorized,
        tlsGetAlpnProtocol: ops.op_node_tls_get_alpn_protocol,
        tlsGetProtocol: ops.op_node_tls_get_protocol,
        tlsSocketAddress: ops.op_node_tls_socket_address,
        tlsServerAddress: ops.op_node_tls_server_address,
        tlsGetPeerCertificate: ops.op_node_tls_get_peer_certificate,
        tlsGetPeerCertificateChain: ops.op_node_tls_get_peer_certificate_chain,
        tlsGetCipher: ops.op_node_tls_get_cipher,
        tlsGetSession: ops.op_node_tls_get_session,
        tlsIsSessionReused: ops.op_node_tls_is_session_reused,
        tlsGetServername: ops.op_node_tls_get_servername,
        tlsGetEphemeralKeyInfo: ops.op_node_tls_get_ephemeral_key_info,
        tlsGetOwnCertificate: ops.op_node_tls_get_own_certificate,
        tlsParseCertificate: ops.op_node_tls_parse_certificate,
        tlsValidateSecureContext: ops.op_node_tls_validate_secure_context,
        http2Connect: (authority, opts) => callWithScrubbedTlsOpts(opts, (normalized) => ops.op_node_http2_connect(authority, normalized)),
        http2SessionNext: ops.op_node_http2_session_next,
        http2SessionPing: ops.op_node_http2_session_ping,
        http2SessionClose: ops.op_node_http2_session_close,
        http2SessionDestroy: ops.op_node_http2_session_destroy,
        http2Request: ops.op_node_http2_request,
        http2StreamNext: ops.op_node_http2_stream_next,
        http2ServerStreamTerminal: ops.op_node_http2_server_stream_terminal,
        http2StreamWriteReserve: ops.op_node_http2_stream_write_reserve,
        http2StreamWrite: ops.op_node_http2_stream_write,
        http2StreamWriteCancel: ops.op_node_http2_stream_write_cancel,
        http2StreamEnd: ops.op_node_http2_stream_end,
        http2StreamClose: ops.op_node_http2_stream_close,
        http2StreamConsume: ops.op_node_http2_stream_consume,
        http2StreamRelease: ops.op_node_http2_stream_release,
        http2ServerListen: (hostName, port, settings, tls, allowHTTP1) => tls === null
            ? ops.op_node_http2_server_listen(hostName, port, { settings, tls: null, allowHttp1: allowHTTP1 })
            : callWithScrubbedTlsOpts(tls, (normalized) => ops.op_node_http2_server_listen(hostName, port, { settings, tls: normalized, allowHttp1: allowHTTP1 })),
        http2ServerNext: ops.op_node_http2_server_next,
        http2ServerClose: ops.op_node_http2_server_close,
        http2ServerGoaway: ops.op_node_http2_server_goaway,
        http2ServerWindow: ops.op_node_http2_server_window,
        http2ServerRespond: ops.op_node_http2_server_respond,
        http2ServerInformational: ops.op_node_http2_server_informational,
        http2ServerTrailers: ops.op_node_http2_server_trailers,
        dnsCancelQuery: ops.op_node_dns_cancel_query,
        dnsLookup: (hostname, opts) => callWithBootPromiseSpecies(() => ops.op_node_dns_lookup(hostname, opts)),
        dnsLookupService: (address, port) => callWithBootPromiseSpecies(() => ops.op_node_dns_lookup_service(address, port)),
        dnsGetServers: ops.op_node_dns_get_servers,
        dnsUdpQuery: (hostname, rrtype, servers, localAddrs, queryOpts) => {
            // Boot-captured intrinsics + indexed copy; never an `async`
            // function returning a bare Array (thenable assimilation
            // would consult a polluted Object.prototype.then). Returns
            // a null-proto { rows } envelope via the species-free
            // reaction op instead.
            const rowsPromise = callWithBootPromiseSpecies(
                () => ops.op_node_dns_udp_query(hostname, rrtype, servers, localAddrs, queryOpts),
            );
            try { __vaelBootDefineProperty(rowsPromise, "constructor", { __proto__: null, value: undefined, writable: true, configurable: true }); } catch {}
            return ops.op_node_util_attach_promise_reaction_derived(
                rowsPromise,
                (rows) => {
                    // The op resolves to a null-proto { rows } envelope
                    // (never a bare Array); unwrap it before copying.
                    if (rows && typeof rows === "object" && !__vaelArrayIsArray(rows) && __vaelHasOwn(rows, "rows")) rows = rows.rows;
                    if (!__vaelArrayIsArray(rows)) return { __proto__: null, rows };
                    const copied = [];
                    const len = rows.length;
                    for (let i = 0; i < len; i++) {
                        let value = rows[i];
                        if (value && typeof value === "object" && !__vaelArrayIsArray(value)) {
                            const copy = {};
                            const keys = __vaelObjectKeys(value);
                            for (let k = 0; k < keys.length; k++) {
                                const key = keys[k];
                                __vaelBootDefineProperty(copy, key, { __proto__: null, value: value[key], writable: true, enumerable: true, configurable: true });
                            }
                            value = copy;
                        }
                        __vaelBootDefineProperty(copied, i, { __proto__: null, value, writable: true, enumerable: true, configurable: true });
                    }
                    return { __proto__: null, rows: copied };
                },
                (__vaelErr) => { throw __vaelErr; },
            );
        },
        asyncContextHook: (hooks) => {
            if (!hooks || typeof hooks.capture !== "function" || typeof hooks.restore !== "function") return;
            if (promiseHooks && typeof promiseHooks.enqueue === "function") {
                promiseHooks.enqueue(hooks.capture, hooks.restore, hooks.isActive, hooks.resolve);
            }
        },
        webFetchAvailable: __WEB_FETCH_AVAILABLE__,
        webFetchStart: (url, method, headers, body, redirect, requestId) => {
            if (typeof url === "string" && url.length > 65536) {
                return Promise.reject(new TypeError("URL exceeds maximum length"));
            }
            const hasBody = body !== null && body !== undefined;
            const rawBody = hasBody ? rejectSab(body) : new Uint8Array(0);
            return ops.op_node_web_fetch_start(url, method, headers, rawBody, hasBody, redirect, requestId);
        },
        webFetchRead: (bodyId) => ops.op_node_web_fetch_read(bodyId),
        webFetchCancel: (requestId) => ops.op_node_web_fetch_cancel(requestId),
        __CJS_HOOK__
    };
    if (ffiEnabled && typeof ops.op_node_ffi_open === "function") {
        host.ffiCheckAccess = ops.op_node_ffi_check_access;
        host.ffiSuffix = ops.op_node_ffi_suffix;
        host.ffiOpen = ops.op_node_ffi_open;
        host.ffiClose = ops.op_node_ffi_close;
        host.ffiSymbol = ops.op_node_ffi_symbol;
        host.ffiCall = ops.op_node_ffi_call;
        host.ffiRead = ops.op_node_ffi_read;
        host.ffiWrite = ops.op_node_ffi_write;
        host.ffiExportBytes = ops.op_node_ffi_export_bytes;
        host.ffiToString = ops.op_node_ffi_to_string;
        host.ffiToArrayBuffer = ops.op_node_ffi_to_array_buffer;
        host.ffiGetRawPointer = ops.op_node_ffi_get_raw_pointer;
        host.ffiRegisterCallback = ops.op_node_ffi_register_callback;
        host.ffiUnregisterCallback = ops.op_node_ffi_unregister_callback;
        host.ffiRefCallbackCheck = ops.op_node_ffi_callback_check;
        host.ffiRefCallback = ops.op_node_ffi_callback_ref;
        host.ffiUnrefCallback = ops.op_node_ffi_callback_unref;
        host.ffiCharSigned = __CHAR_SIGNED__;
    }
    Object.setPrototypeOf(host, null);
    // Keep optional extension points own and inert; consumers capture these
    // values during factory initialization rather than probing the record later.
    host.createRequire = undefined;
    // Snapshot the installed console before user code can replace it. The
    // core factory reads this own property and must not touch the global.
    host.bootstrapConsole = globalThis.console;
    // Pristine EventEmitter capture (W5-1): `node:events` reports its
    // ctor/methods through this callback when it is first built, so
    // `__vaelWorkerEnv` can stay lazy (no eager `node:events` compile
    // at startup) while still handing the worker host the values as
    // built, before any guest mutation. First report wins.
    let wtEventEmitterCtor = null;
    let wtListenerCountIntrinsic = null;
    let wtOnceIntrinsic = null;
    host.__vaelOnEventsBuilt = (ctor, listenerCount, once) => { if (wtEventEmitterCtor === null) { wtEventEmitterCtor = ctor; wtListenerCountIntrinsic = listenerCount; wtOnceIntrinsic = once; } };
    Object.freeze(host);
    // Captured eagerly at bootstrap (before guest code runs), never
    // re-read from the live global inside the deferred worker-env getter.
    const queueMicrotaskFn = typeof queueMicrotask === "function" ? queueMicrotask : null;
    const setReportExceptionCallback = typeof Deno.core.setReportExceptionCallback === "function"
        ? Deno.core.setReportExceptionCallback.bind(Deno.core)
        : null;
    const wtIntrinsics = Object.freeze({
        apply: Reflect.apply,
        weakMapGet: WeakMap.prototype.get,
        weakMapSet: WeakMap.prototype.set,
        weakMapHas: WeakMap.prototype.has,
        WeakMapCtor: WeakMap,
        MapCtor: Map,
        mapGet: Map.prototype.get,
        mapSet: Map.prototype.set,
        arrayIsArray: Array.isArray,
        objectKeys: Object.keys,
        objectCreate: Object.create,
        objectFreeze: Object.freeze,
        objectProto: Object.prototype,
        getPrototypeOf: Object.getPrototypeOf,
        setPrototypeOf: Object.setPrototypeOf,
        jsonStringify: JSON.stringify,
        stringOf: String,
        defineProperty: Object.defineProperty,
        hasOwnProperty: Object.prototype.hasOwnProperty,
        ErrorCtor: Error,
        TypeErrorCtor: TypeError,
        RangeErrorCtor: RangeError,
        PromiseCtor: Promise,
        promiseResolve: Promise.resolve,
        promiseReject: Promise.reject,
        promiseThen: Promise.prototype.then,
        mathFloor: Math.floor,
        numberIsFinite: Number.isFinite,
        numberIsSafeInteger: Number.isSafeInteger,
        arraySlice: Array.prototype.slice,
        arrayFilter: Array.prototype.filter,
        arrayPush: Array.prototype.push,
        stringSlice: String.prototype.slice,
    });
    // Snapshot-baked binders were captured above (and their globals
    // deleted); on the source path they are absent and the substituted
    // factory/platform expressions below provide the real ones. Both
    // platform branches resolve to the per-path binder expression
    // (snapshot binder call when baked, source call otherwise).
    const __vaelWebPlatform = typeof __vaelSnapWebPlatformFn === "function" ? __WEB_PLATFORM_SNAP__ : __WEB_PLATFORM__;
    const root = (typeof __vaelSnapFactory === "function" ? __vaelSnapFactory : (__FACTORY__))(host, ops.op_node_load_lazy_group, __vaelWebPlatform);
    // Publish the wheel timer-work-ids reader attached to `node:timers`
    // by timers.js for `vael:test` leak detection. On the snapshot path
    // the factory ran at build time against stub hosts, whose
    // delegating `registerTimerWorkIds` dropped the reader; the
    // prebuilt `timersMod` carries it, so (re-)register it here with
    // the real host. First build wins, so the source path (already
    // registered during factory construction) is unaffected.
    try {
        const timersForWorkIds = root["node:timers"];
        const timerWorkIdsReader = timersForWorkIds
            ? timersForWorkIds[Symbol.for("vael.internal.timerWorkIds")]
            : undefined;
        if (typeof timerWorkIdsReader === "function"
            && typeof host.registerTimerWorkIds === "function") {
            host.registerTimerWorkIds(timerWorkIdsReader);
        }
    } catch {}
    // On the startup-snapshot path `root` was prebuilt at build time
    // against stub hosts, so `host.__vaelOnEventsBuilt` did not fire
    // in this runtime. `node:events` is already an eager own entry on
    // `root`, so capture its pristine ctor/methods here pre-guest when
    // the callback did not already report them.
    if (wtEventEmitterCtor === null && __vaelHasOwn(root, "node:events")) {
        const eventsForBoot = root["node:events"];
        if (eventsForBoot && typeof eventsForBoot.EventEmitter === "function") {
            wtEventEmitterCtor = eventsForBoot.EventEmitter;
            wtListenerCountIntrinsic = wtEventEmitterCtor.prototype.listenerCount;
            wtOnceIntrinsic = wtEventEmitterCtor.prototype.once;
        }
    }
    // W5-1: pristine EventEmitter pieces are captured via the
    // `host.__vaelOnEventsBuilt` callback registered above (fired by
    // `node:events` itself as it is built, before its exports reach
    // guest code), not by an eager `root["node:events"]` read here:
    // that read forced the `node:events` lazy group (~159 KB) to
    // compile at every startup. `__vaelWorkerEnv` is likewise built
    // lazily on first read; building it eagerly forced the same
    // compile even when worker threads are never used. The only
    // reader is the worker-host init, which runs when
    // `node:worker_threads` is first built. The getter caches after
    // the first build, so repeated reads return the identical bag.
    let wtEnvCache = null;
    Object.defineProperty(root, "__vaelWorkerEnv", {
        enumerable: false,
        configurable: true,
        get() {
            if (wtEnvCache === null) {
                // Prefer the pristine EventEmitter pieces reported by
                // `node:events` via `host.__vaelOnEventsBuilt`. When
                // none have been reported yet, trigger the lazy build
                // here: the callback fires with the pristine values
                // before `root["node:events"]` returns to this getter
                // (and before any guest code can observe the module),
                // so the reported pieces are used below. Only if the
                // callback never fired (e.g. a module cached before
                // the callback was registered) fall back to a live read.
                let eventEmitterCtor = wtEventEmitterCtor;
                let listenerCountIntrinsic = wtListenerCountIntrinsic;
                let onceIntrinsic = wtOnceIntrinsic;
                if (eventEmitterCtor === null) {
                    const eventsMod = root["node:events"];
                    eventEmitterCtor = wtEventEmitterCtor;
                    listenerCountIntrinsic = wtListenerCountIntrinsic;
                    onceIntrinsic = wtOnceIntrinsic;
                    if (eventEmitterCtor === null) {
                        eventEmitterCtor = eventsMod.EventEmitter;
                        listenerCountIntrinsic = eventEmitterCtor.prototype.listenerCount;
                        onceIntrinsic = eventEmitterCtor.prototype.once;
                    }
                }
                wtEnvCache = wtIntrinsics.objectFreeze({
                    __proto__: null,
                    ops,
                    unrefOpPromise,
                    setReportExceptionCallback,
                    EventEmitterCtor: eventEmitterCtor,
                    listenerCountIntrinsic,
                    onceIntrinsic,
                    queueMicrotaskFn,
                    intrinsics: wtIntrinsics,
                });
            }
            return wtEnvCache;
        },
    });
    Object.defineProperty(root, "__vaelLoadWorkerHost", {
        value: ops.op_node_load_worker_host,
        enumerable: false,
        configurable: true,
        writable: false,
    });
    return root;
}
