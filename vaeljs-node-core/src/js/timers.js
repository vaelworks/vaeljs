    // -------------------------------------------------------------------------
    // node:timers & node:timers/promises (V8 and Lite)
    // -------------------------------------------------------------------------
    let timersMod = null;
    let timersPromisesMod = null;
    // Boot-captured `Timeout.prototype.unref`, assigned below at class
    // definition time (before any guest code can run) for internal
    // consumers such as the WebSocket implementation. Capturing the
    // bound method here -- rather than reading it off a timer handle
    // later -- keeps a guest replacement of `Timeout.prototype.unref`
    // from hijacking those internal calls.
    let bootTimeoutUnref = null;

    if (hasTimers) {
        // NTIM-02: capture the Promise constructor/intrinsics at factory
        // time so guest replacement of the ambient Promise binding cannot
        // change the settlement path of promise timers.
        const NativePromiseCtor = bootProtos.NativePromise;

        const makeAbortErrorTimer = (signal) => {
            // NTIM-14: always an AbortError carrying the reason as `cause`
            // (Node: `new AbortError(undefined, { cause })`), never the raw
            // reason itself.
            const err = new makeError("The operation was aborted");
            err.name = "AbortError";
            defineDataProp(err, "code", "ABORT_ERR");
            const reason = signal ? signal.reason : undefined;
            if (reason !== undefined) {
                objectDefineProperty(err, "cause", {
                    __proto__: null,
                    value: reason,
                    writable: true,
                    enumerable: false,
                    configurable: true,
                });
            }
            return err;
        };

        // NTIM-03/NTIM-16: numeric/string timer ids are honoured only when
        // the owner coerced the handle through `[Symbol.toPrimitive]`
        // (Node's `knownTimersById`), never for guessed sequential ids.
        const knownTimersById = new makeMap();
        const mapGetIntrinsic = bootProtos.mapGetIntrinsic;
        const mapSetIntrinsic = bootProtos.mapSetIntrinsic;
        const mapDeleteIntrinsic = bootProtos.mapDeleteIntrinsic;
        // SEC-M2: native timer IDs live in a module-private WeakMap, never
        // in a writable `this._id` field guest code can forge
        // (`mine._id = victimId; clearTimeout(mine)` must not cancel the
        // victim). `publicId` is the numeric id first returned by
        // `[Symbol.toPrimitive]`; it is preserved across `refresh()` so
        // `clearTimeout(id)` keeps cancelling the re-armed timer.
        const timerPrivateState = new makeWeakMap();
        const timerDisposeSymbol = bootProtos.NativeSymbol.dispose;
        // R3-M1: disposing an abort subscription must NEVER block the
        // critical teardown that follows (clearTimeout/clearImmediate/
        // kill/reject). Swallow dispose faults at this single choke point.
        function disposeAbortSub(sub) {
            if (!sub) return;
            try {
                sub[timerDisposeSymbol]();
            } catch {
                // Ignore: callers run their critical cleanup regardless.
            }
        }
        function timerStateOf(handle) {
            let state = weakMapGet(timerPrivateState, handle);
            if (!state) {
                state = { nativeId: null, publicId: null, node: null, dueNode: null, wheelTimer: false, workId: null };
                weakMapSet(timerPrivateState, handle, state);
            }
            return state;
        }

        // W5-2: pure-JS coalesced timer wheel. Guest Timeout timers live
        // in an indexed JS min-heap (deadline, seq); at most
        // one native host timer (`host.timerSchedule`) is armed for the
        // earliest live deadline. Per-request arm+clear churn (HTTP socket
        // timeouts) therefore costs zero Rust timer ops in steady state:
        // inserts only re-arm when they precede the current wake deadline,
        // clears are pure JS unless the wake's ref state must flip (sole
        // ref'd timer cleared / last ref dropped), and that flip is
        // coalesced into one microtask so the common synchronous
        // setTimeout()+unref() socket pattern performs no host call.
        // Boot-captured microtask/clock primitives only: the factory
        // `bootQueueMicrotask` / `dateNow` dep bindings (and
        // `bootProtos.dateNow`) are captured before guest code runs, so
        // a guest replacing the live globals can never divert wheel
        // scheduling or wakeup checks.
        const wheelQueueMicrotask = typeof bootQueueMicrotask === "function"
            ? bootQueueMicrotask
            : (typeof queueMicrotask === "function" ? queueMicrotask : null);
        const wheelDateNowFn = typeof bootProtos.dateNow === "function"
            ? bootProtos.dateNow
            : (typeof dateNow === "function" ? dateNow : null);
        const wheelHrtimeMsFn = typeof host.processHrtimeMs === "function" ? host.processHrtimeMs : null;
        const wheelHrtimeNanosFn = wheelHrtimeMsFn === null && typeof host.processHrtimeNanos === "function"
            ? host.processHrtimeNanos
            : null;
        const NativeNumberForWheel = bootProtos.NativeNumber;
        function wheelNowMs() {
            if (wheelHrtimeMsFn !== null) return reflectApplyIntrinsic(wheelHrtimeMsFn, host, []);
            if (wheelHrtimeNanosFn !== null) return NativeNumberForWheel(reflectApplyIntrinsic(wheelHrtimeNanosFn, host, [])) / 1e6;
            if (wheelDateNowFn !== null) return wheelDateNowFn();
            return 0;
        }
        // The host async op behind `host.timerSchedule` attaches its
        // internal promise reaction synchronously, consulting
        // `Promise[Symbol.species]` and `Promise.prototype.constructor`
        // (V8). A wake re-armed while guest code has poisoned either
        // descriptor would throw and strand every live timer, so run
        // host timer calls inside a species shield: install the
        // factory-time boot descriptors for the synchronous call, then
        // restore whatever guest descriptor was there. Best-effort: if
        // a descriptor cannot be installed (non-configurable or an
        // engine quirk), the call runs unshielded as before.
        const wheelSpeciesSymbol = bootProtos.NativeSymbol.species;
        let wheelBootSpeciesDesc = null;
        try {
            const bootSpeciesDesc = typeof wheelSpeciesSymbol === "symbol"
                ? getOwnPropertyDescriptor(NativePromiseCtor, wheelSpeciesSymbol)
                : undefined;
            if (bootSpeciesDesc && typeof bootSpeciesDesc.get === "function") {
                wheelBootSpeciesDesc = {
                    __proto__: null,
                    get: bootSpeciesDesc.get,
                    set: undefined,
                    enumerable: bootSpeciesDesc.enumerable === true,
                    configurable: true,
                };
            }
        } catch {}
        const wheelBootCtorDesc = {
            __proto__: null,
            value: NativePromiseCtor,
            writable: true,
            enumerable: false,
            configurable: true,
        };
        function wheelHostCall(thunk) {
            let savedSpeciesDesc = null;
            let savedCtorDesc = null;
            let speciesInstalled = false;
            let ctorInstalled = false;
            try {
                if (wheelBootSpeciesDesc !== null) {
                    const curSpeciesDesc = getOwnPropertyDescriptor(NativePromiseCtor, wheelSpeciesSymbol);
                    if (!curSpeciesDesc || curSpeciesDesc.configurable !== false) {
                        savedSpeciesDesc = curSpeciesDesc === undefined ? false : curSpeciesDesc;
                        objectDefineProperty(NativePromiseCtor, wheelSpeciesSymbol, wheelBootSpeciesDesc);
                        speciesInstalled = true;
                    }
                }
            } catch {}
            try {
                const curCtorDesc = getOwnPropertyDescriptor(NativePromiseCtor.prototype, "constructor");
                if (!curCtorDesc || curCtorDesc.configurable !== false) {
                    savedCtorDesc = curCtorDesc === undefined ? false : curCtorDesc;
                    objectDefineProperty(NativePromiseCtor.prototype, "constructor", wheelBootCtorDesc);
                    ctorInstalled = true;
                }
            } catch {}
            try {
                return thunk();
            } finally {
                if (speciesInstalled) {
                    try {
                        if (savedSpeciesDesc === false) delete NativePromiseCtor[wheelSpeciesSymbol];
                        else if (savedSpeciesDesc) objectDefineProperty(NativePromiseCtor, wheelSpeciesSymbol, savedSpeciesDesc);
                    } catch {}
                }
                if (ctorInstalled) {
                    try {
                        if (savedCtorDesc === false) delete NativePromiseCtor.prototype.constructor;
                        else if (savedCtorDesc) objectDefineProperty(NativePromiseCtor.prototype, "constructor", savedCtorDesc);
                    } catch {}
                }
            }
        }
        const wheelHeap = { __proto__: null };
        let wheelHeapLen = 0;
        let wheelSeq = 0;
        let wheelWorkSeq = 0;
        let wheelRefCount = 0;
        // NTIM-19/SEC-H5: preserve the old host-table active-timer cap
        // (4096) in JS now that Timeout timers no longer allocate a
        // native slot each; exceeding it throws ERR_OUT_OF_RANGE.
        let wheelLiveCount = 0;
        const WHEEL_MAX_LIVE_TIMERS = 4096;
        let wheelWakeId = null;
        let wheelWakeDeadline = 0;
        let wheelWakeRef = false;
        let wheelCheckPending = false;
        let wheelNextPublicId = 0x40000000;
        function wheelLess(a, b) {
            return a.deadline < b.deadline || (a.deadline === b.deadline && a.seq < b.seq);
        }
        function wheelHeapSwap(i, j) {
            const a = wheelHeap[i];
            const b = wheelHeap[j];
            wheelHeap[i] = b;
            wheelHeap[j] = a;
            a.heapIdx = j;
            b.heapIdx = i;
        }
        function wheelSiftUp(i) {
            while (i > 0) {
                const parent = (i - 1) >> 1;
                if (!wheelLess(wheelHeap[i], wheelHeap[parent])) break;
                wheelHeapSwap(i, parent);
                i = parent;
            }
        }
        function wheelSiftDown(i) {
            for (;;) {
                const left = i * 2 + 1;
                const right = left + 1;
                let smallest = i;
                if (left < wheelHeapLen && wheelLess(wheelHeap[left], wheelHeap[smallest])) smallest = left;
                if (right < wheelHeapLen && wheelLess(wheelHeap[right], wheelHeap[smallest])) smallest = right;
                if (smallest === i) break;
                wheelHeapSwap(i, smallest);
                i = smallest;
            }
        }
        function wheelHeapPush(node) {
            node.heapIdx = wheelHeapLen;
            wheelHeap[wheelHeapLen] = node;
            wheelHeapLen++;
            wheelSiftUp(node.heapIdx);
        }
        function wheelHeapPop() {
            const top = wheelHeap[0];
            const last = wheelHeap[wheelHeapLen - 1];
            wheelHeapLen--;
            delete wheelHeap[wheelHeapLen];
            if (top !== undefined) top.heapIdx = -1;
            if (wheelHeapLen > 0) {
                wheelHeap[0] = last;
                last.heapIdx = 0;
                wheelSiftDown(0);
            }
            return top;
        }
        function wheelHeapRemove(node) {
            const idx = node.heapIdx;
            if (idx < 0) return;
            const last = wheelHeap[wheelHeapLen - 1];
            wheelHeapLen--;
            delete wheelHeap[wheelHeapLen];
            node.heapIdx = -1;
            if (idx !== wheelHeapLen) {
                wheelHeap[idx] = last;
                last.heapIdx = idx;
                if (idx > 0 && wheelLess(last, wheelHeap[(idx - 1) >> 1])) wheelSiftUp(idx);
                else wheelSiftDown(idx);
            }
        }
        function wheelArmWake() {
            if (wheelHeapLen === 0) return;
            const deadline = wheelHeap[0].deadline;
            let delay = deadline - wheelNowMs();
            if (!(delay > 0)) delay = 0;
            wheelWakeDeadline = deadline;
            wheelWakeRef = wheelRefCount > 0;
            const wakeRef = wheelWakeRef;
            wheelWakeId = wheelHostCall(() => {
                const id = host.timerSchedule(delay, false, wheelDrain);
                if (!wakeRef && typeof host.timerUnref === "function") host.timerUnref(id);
                return id;
            });
        }
        function wheelEnsureWakeRef() {
            if (wheelHeapLen === 0) {
                if (wheelWakeId !== null) {
                    const id = wheelWakeId;
                    wheelWakeId = null;
                    wheelWakeDeadline = 0;
                    wheelWakeRef = false;
                    if (typeof host.timerCancel === "function") wheelHostCall(() => host.timerCancel(id));
                }
                return;
            }
            if (wheelWakeId === null) {
                wheelArmWake();
                return;
            }
            const wantRef = wheelRefCount > 0;
            if (wantRef !== wheelWakeRef) {
                wheelWakeRef = wantRef;
                const wakeId = wheelWakeId;
                if (wantRef) {
                    if (typeof host.timerRef === "function") wheelHostCall(() => host.timerRef(wakeId));
                } else if (typeof host.timerUnref === "function") wheelHostCall(() => host.timerUnref(wakeId));
            }
        }
        function wheelScheduleCheck() {
            if (wheelWakeId === null) {
                if (wheelHeapLen === 0) return;
            } else if (wheelHeapLen === 0) {
                // Sole wake must be cancelled so the loop can exit.
            } else if ((wheelRefCount > 0) === wheelWakeRef) {
                return;
            }
            if (wheelQueueMicrotask === null) {
                wheelEnsureWakeRef();
                return;
            }
            if (wheelCheckPending) return;
            wheelCheckPending = true;
            wheelQueueMicrotask(() => {
                wheelCheckPending = false;
                wheelEnsureWakeRef();
            });
        }
        function wheelIsPending(state) {
            return state.node !== null || state.dueNode !== null;
        }
        // Cancel the heap/due node of a Timeout (indexed heap removal).
        // Returns nothing; ref accounting is pure JS.
        function wheelCancelTimer(handle) {
            const state = weakMapGet(timerPrivateState, handle);
            if (!state || !state.wheelTimer) return;
            if (!wheelIsPending(state)) return;
            wheelLiveCount--;
            if (handle._hasRef) wheelRefCount--;
            if (state.node !== null) {
                const node = state.node;
                state.node = null;
                node.cancelled = true;
                wheelHeapRemove(node);
            }
            if (state.dueNode !== null) {
                state.dueNode.cancelled = true;
                state.dueNode = null;
            }
        }
        function wheelDrain() {
            wheelWakeId = null;
            wheelWakeDeadline = 0;
            wheelWakeRef = false;
            const now = wheelNowMs();
            // Node.js semantics: at most ONE due timer fires per host
            // wakeup. Microtasks and process.nextTick queued by that
            // timer's callback must drain (by returning to the host
            // event loop) before the next already-due timer runs.
            // Firing a whole due batch synchronously (the old wheel
            // behaviour) ran cb2 before cb1's nextTick/microtasks.
            let node = null;
            let handle = null;
            let state = null;
            for (;;) {
                if (wheelHeapLen === 0) break;
                const top = wheelHeap[0];
                if (top.deadline > now) break;
                wheelHeapPop();
                const topHandle = top.handle;
                const topState = weakMapGet(timerPrivateState, topHandle);
                // Skip stale/cancelled tops until the one live due node.
                if (!topState || topState.node !== top) continue;
                topState.node = null;
                topState.dueNode = top;
                node = top;
                handle = topHandle;
                state = topState;
                break;
            }
            if (node === null) {
                // Nothing live was due (empty heap, all tops stale, or
                // an early wake): re-arm for the next live deadline.
                // A failed re-arm is retried by wheelScheduleCheck.
                if (wheelHeapLen > 0) {
                    try {
                        wheelArmWake();
                    } catch {}
                }
                wheelScheduleCheck();
                return;
            }
            if (handle._isRepeat) {
                // Pre-schedule the next tick before invoking (period
                // anchored at this drain, like the old host backend).
                const nextNode = {
                    deadline: now + handle._delay,
                    seq: wheelSeq++,
                    handle,
                    cancelled: false,
                    heapIdx: -1,
                    invoke: node.invoke,
                };
                state.node = nextNode;
                wheelHeapPush(nextNode);
            } else {
                // Drop live/ref accounting BEFORE arming the next wake
                // so that wake is armed with the exact post-fire ref
                // state. Safe for self-interaction in the callback:
                // _destroyed is set and dueNode is cleared below
                // before invoke, so clearTimeout/ref/unref on this
                // handle inside its own callback remain no-ops for
                // accounting (wheelIsPending is false), exactly as
                // when the counts dropped inside the old batch loop.
                wheelLiveCount--;
                if (handle._hasRef) wheelRefCount--;
                handle._destroyed = true;
            }
            // Arm the next wake BEFORE invoking: if another timer is
            // already due, wheelArmWake schedules a 0ms host timer,
            // yielding to the host loop so cb1's microtasks/nextTick
            // drain before the next due timer fires. A failed re-arm
            // must never suppress this callback: wheelScheduleCheck
            // below retries the arm.
            if (wheelHeapLen > 0) {
                try {
                    wheelArmWake();
                } catch {}
            }
            if (!handle._isRepeat) {
                unregisterKnownTimer(handle);
                setTimerNativeId(handle, null);
            }
            if (state && state.dueNode === node) state.dueNode = null;
            if (!node.cancelled) {
                try {
                    node.invoke();
                } catch (err) {
                    // Unhandled throw (the invoke wrapper rethrows only
                    // when no `uncaughtException` listener handled it):
                    // stop a repeating interval like the old host
                    // backend, then rethrow as before.
                    if (handle._isRepeat) {
                        wheelCancelTimer(handle);
                        handle._destroyed = true;
                        setTimerNativeId(handle, null);
                    }
                    wheelScheduleCheck();
                    throw err;
                }
            }
            // Re-check wake ref state after the callback: it may have
            // ref'd/unref'd/cleared/scheduled timers (including
            // itself, for a repeating interval).
            wheelScheduleCheck();
        }
        function getTimerNativeId(handle) {
            const state = weakMapGet(timerPrivateState, handle);
            return state ? state.nativeId : null;
        }
        function setTimerNativeId(handle, id) {
            timerStateOf(handle).nativeId = id;
        }
        function unrefTimerHandle(handle) {
            const wasRef = handle._hasRef;
            handle._hasRef = false;
            const state = weakMapGet(timerPrivateState, handle);
            if (state && state.wheelTimer) {
                if (wasRef && wheelIsPending(state)) wheelRefCount--;
                wheelScheduleCheck();
                return;
            }
            const nativeId = getTimerNativeId(handle);
            if (nativeId !== null && typeof host.timerUnref === "function") {
                host.timerUnref(nativeId);
            }
        }
        function unregisterKnownTimer(handle) {
            const state = weakMapGet(timerPrivateState, handle);
            const publicId = state ? state.publicId : null;
            if (publicId !== null && publicId !== undefined
                && mapGetIntrinsic(knownTimersById, publicId) === handle) {
                mapDeleteIntrinsic(knownTimersById, publicId);
            }
        }

        // NTIM-15: a throwing timer/immediate callback goes to
        // `uncaughtException` when a listener is installed (and the timer
        // keeps its Node scheduling semantics — intervals continue). With
        // no listener the throw propagates to the engine fallback (V8's
        // rejection bridge / Lite's fatal error), preserving prior behavior.
        function reportTimerCallbackThrow(err) {
            try {
                if (typeof processMod !== "undefined" && processMod !== null
                    && typeof processMod.emit === "function"
                    && typeof processMod.listenerCount === "function"
                    && processMod.listenerCount("uncaughtException") > 0) {
                    processMod.emit("uncaughtException", err);
                    return true;
                }
            } catch {
                // SEC-L1: a throwing `uncaughtException` listener is NOT
                // handled — return false so the original error escalates
                // to the runtime instead of being swallowed.
                return false;
            }
            return false;
        }

        class Timeout {
            constructor(callback, delay, args, isRepeat) {
                this._callback = callback;
                this._delay = delay;
                this._args = args;
                this._isRepeat = isRepeat;
                this._destroyed = false;
                this._hasRef = true;
                timerStateOf(this);
                this._schedule();
            }

            _schedule() {
                if (this._destroyed || typeof this._callback !== "function") return;
                if (wheelLiveCount >= WHEEL_MAX_LIVE_TIMERS) {
                    throw makeNodeError(makeRangeError, "ERR_OUT_OF_RANGE", "Maximum number of active timers exceeded");
                }
                wheelLiveCount++;
                const cb = wrapAsyncCallback ? wrapAsyncCallback(this._callback) : this._callback;
                const args = this._args;
                const handle = this;
                const state = timerStateOf(this);
                state.wheelTimer = true;
                // Stable per-handle work identity for vael:test leak
                // detection (survives interval ticks and refresh()).
                if (state.workId === null) state.workId = ++wheelWorkSeq;
                const node = {
                    deadline: wheelNowMs() + this._delay,
                    seq: wheelSeq++,
                    handle,
                    cancelled: false,
                    heapIdx: -1,
                    invoke: () => {
                        try {
                            reflectApplyIntrinsic(cb, undefined, args);
                        } catch (err) {
                            if (!reportTimerCallbackThrow(err)) throw err;
                        }
                    },
                };
                state.node = node;
                if (this._hasRef) wheelRefCount++;
                // JS-allocated public id space (preserved across refresh
                // via `publicId`); disjoint from host Immediate ids.
                const publicNativeId = wheelNextPublicId;
                wheelNextPublicId++;
                if (wheelNextPublicId > 0x7fffffff) wheelNextPublicId = 0x40000000;
                setTimerNativeId(this, publicNativeId);
                wheelHeapPush(node);
                if (wheelWakeId === null) {
                    wheelArmWake();
                } else if (wheelHeapLen > 0 && wheelHeap[0].deadline < wheelWakeDeadline) {
                    const staleWakeId = wheelWakeId;
                    if (typeof host.timerCancel === "function") wheelHostCall(() => host.timerCancel(staleWakeId));
                    wheelWakeId = null;
                    wheelArmWake();
                } else {
                    wheelScheduleCheck();
                }
            }

            ref() {
                const wasRef = this._hasRef;
                this._hasRef = true;
                if (!wasRef && !this._destroyed) {
                    const state = weakMapGet(timerPrivateState, this);
                    if (state && state.wheelTimer && wheelIsPending(state)) {
                        wheelRefCount++;
                        wheelScheduleCheck();
                    }
                }
                return this;
            }

            unref() {
                const wasRef = this._hasRef;
                this._hasRef = false;
                if (wasRef && !this._destroyed) {
                    const state = weakMapGet(timerPrivateState, this);
                    if (state && state.wheelTimer && wheelIsPending(state)) {
                        wheelRefCount--;
                        wheelScheduleCheck();
                    }
                }
                return this;
            }

            hasRef() {
                return this._hasRef;
            }

            refresh() {
                // Node: after `clearTimeout` the callback/args are released
                // and `refresh()` is a no-op; after firing they are retained
                // so the timer can be re-armed.
                if (typeof this._callback !== "function") return this;
                // REV-3: preserve the previously registered public
                // numeric id (`knownTimersById` still maps it to this
                // handle); only the pending heap node is replaced, so
                // `const id = +t; t.refresh(); clearTimeout(id)`
                // cancels the refreshed timer (Node v26.14.0). Pure JS:
                // remove the old node (ref accounting in
                // wheelCancelTimer), then `_schedule` re-arms.
                wheelCancelTimer(this);
                setTimerNativeId(this, null);
                wheelScheduleCheck();
                this._destroyed = false;
                this._schedule();
                // R3-REV-2: when a fired timer unregistered its public
                // id (see `_schedule`), rearming must re-register the
                // EXISTING publicId so `clearTimeout(id)` with the id
                // obtained via `+t` BEFORE firing still cancels the
                // refreshed timer (Node v26.14.0 fires once).
                const state = weakMapGet(timerPrivateState, this);
                if (state && state.publicId !== null && state.publicId !== undefined) {
                    mapSetIntrinsic(knownTimersById, state.publicId, this);
                }
                return this;
            }

            close() {
                clearTimeoutFn(this);
                return this;
            }

            [Symbol.toPrimitive]() {
                // NTIM-16: register in the known-timers table (so
                // `clearTimeout(Number(t))` / `` `${t}` `` work) and return
                // the host-visible numeric id, as Node does.
                const state = timerStateOf(this);
                if (state.publicId !== null) {
                    // REV-4: a destroyed handle returns its existing public
                    // id WITHOUT re-registering in `knownTimersById`
                    // (re-registering would leak the handle forever).
                    if (!this._destroyed) {
                        mapSetIntrinsic(knownTimersById, state.publicId, this);
                    }
                    return state.publicId;
                }
                if (this._destroyed || state.nativeId === null || state.nativeId === undefined) {
                    return 0;
                }
                state.publicId = state.nativeId;
                mapSetIntrinsic(knownTimersById, state.publicId, this);
                return state.publicId;
            }

            [Symbol.dispose]() {
                clearTimeoutFn(this);
            }
        }

        bootTimeoutUnref = fnCallBind(Timeout.prototype.unref);

        class Immediate {
            constructor(callback, args) {
                this._callback = callback;
                this._args = args;
                this._destroyed = false;
                this._hasRef = true;
                timerStateOf(this);
                const cb = wrapAsyncCallback ? wrapAsyncCallback(callback) : callback;
                const nativeId = host.timerImmediate(() => {
                    if (this._destroyed) return;
                    this._destroyed = true;
                    setTimerNativeId(this, null);
                    // NTIM-08: immediates have no `refresh()`, so release the
                    // callback/args once fired (mirrors Node's cleanImmediate).
                    this._callback = null;
                    this._args = null;
                    try {
                        reflectApplyIntrinsic(cb, undefined, args);
                    } catch (err) {
                        if (!reportTimerCallbackThrow(err)) throw err;
                    }
                });
                setTimerNativeId(this, nativeId);
            }

            ref() {
                this._hasRef = true;
                const nativeId = getTimerNativeId(this);
                if (!this._destroyed && nativeId !== null && typeof host.timerRef === "function") {
                    host.timerRef(nativeId);
                }
                return this;
            }

            unref() {
                this._hasRef = false;
                const nativeId = getTimerNativeId(this);
                if (!this._destroyed && nativeId !== null && typeof host.timerUnref === "function") {
                    host.timerUnref(nativeId);
                }
                return this;
            }

            hasRef() {
                return this._hasRef;
            }

            [Symbol.dispose]() {
                clearImmediateFn(this);
            }
        }

        // NTIM-12/NTIM-21: Node emits `TimeoutOverflowWarning` on every
        // overflow (> 2^31-1, including Infinity) and clamps the delay to
        // 1 ms; `TimeoutNaNWarning`/`TimeoutNegativeWarning` fire only once.
        const TIMER_MAX_DELAY = 2147483647;
        let timerNaNWarned = false;
        let timerNegativeWarned = false;
        function emitTimerWarning(message, name) {
            try {
                if (typeof processMod !== "undefined" && processMod !== null
                    && typeof processMod.emitWarning === "function") {
                    processMod.emitWarning(message, { type: name });
                }
            } catch {
                // Warning delivery must never break scheduling.
            }
        }

        function normalizeTimerDelay(delay) {
            if (delay === undefined) return 1;
            if (typeof delay === "bigint") {
                // Node: `after *= 1` throws for BigInt delays.
                throw new makeTypeError("Cannot mix BigInt and other types, use explicit conversions");
            }
            const n = bootProtos.NativeNumber(delay);
            if (numberIsNaN(n)) {
                if (!timerNaNWarned) {
                    timerNaNWarned = true;
                    emitTimerWarning("NaN is not a number.\nTimeout duration was set to 1.", "TimeoutNaNWarning");
                }
                return 1;
            }
            if (!numberIsFinite(n)) {
                emitTimerWarning(`${n} does not fit into a 32-bit signed integer.\nTimeout duration was set to 1.`, "TimeoutOverflowWarning");
                return 1;
            }
            if (n < 0) {
                if (!timerNegativeWarned) {
                    timerNegativeWarned = true;
                    emitTimerWarning(`${n} is a negative number.\nTimeout duration was set to 1.`, "TimeoutNegativeWarning");
                }
                return 1;
            }
            if (n < 1) return 1;
            if (n > TIMER_MAX_DELAY) {
                emitTimerWarning(`${n} does not fit into a 32-bit signed integer.\nTimeout duration was set to 1.`, "TimeoutOverflowWarning");
                return 1;
            }
            return mathTrunc(n);
        }

        function setTimeoutFn(callback, delay, ...args) {
            if (typeof callback !== "function") {
                throw makeNodeError(makeTypeError, "ERR_INVALID_ARG_TYPE", "Callback must be a function");
            }
            return new Timeout(callback, normalizeTimerDelay(delay), args, false);
        }

        function clearTimeoutFn(id) {
            if (id instanceof Timeout) {
                unregisterKnownTimer(id);
                // W5-2: O(log n) pure-JS heap removal (no Rust op);
                // wheelScheduleCheck only flips/cancels the single wake
                // when this was the sole ref'd timer (or the heap empties).
                wheelCancelTimer(id);
                id._destroyed = true;
                setTimerNativeId(id, null);
                wheelScheduleCheck();
                // NTIM-08: release callback/args on clear (Node's cleanTimer
                // on unenroll) so retained handles do not pin closures/args.
                id._callback = null;
                id._args = null;
            } else if (typeof id === "number" || typeof id === "string") {
                // NTIM-03: only ids the owner coerced via
                // `[Symbol.toPrimitive]` (registered in knownTimersById)
                // resolve; guessed ids are a no-op, matching Node.
                const numId = typeof id === "string" ? bootProtos.NativeNumber(id) : id;
                const handle = mapGetIntrinsic(knownTimersById, numId);
                if (handle !== undefined) clearTimeoutFn(handle);
            }
        }

        function setIntervalFn(callback, delay, ...args) {
            if (typeof callback !== "function") {
                throw makeNodeError(makeTypeError, "ERR_INVALID_ARG_TYPE", "Callback must be a function");
            }
            return new Timeout(callback, normalizeTimerDelay(delay), args, true);
        }

        function clearIntervalFn(id) {
            clearTimeoutFn(id);
        }

        function setImmediateFn(callback, ...args) {
            if (typeof callback !== "function") {
                throw makeNodeError(makeTypeError, "ERR_INVALID_ARG_TYPE", "Callback must be a function");
            }
            return new Immediate(callback, args);
        }

        function clearImmediateFn(id) {
            if (id instanceof Immediate) {
                const nativeId = getTimerNativeId(id);
                id._destroyed = true;
                if (nativeId !== null) {
                    setTimerNativeId(id, null);
                    host.timerCancel(nativeId);
                }
                id._callback = null;
                id._args = null;
            }
        }

        // NTIM-17: strict promise-timer validation (Node rejects, never
        // silently coerces). All option fields are read into locals before
        // arming (NTIM-04) so a throwing getter cannot leak a ref'd timer.
        function validatePromiseTimerOptions(options) {
            if (options !== undefined) {
                if (options === null || typeof options !== "object" || arrayIsArray(options)) {
                    throw makeNodeError(
                        makeTypeError,
                        "ERR_INVALID_ARG_TYPE",
                        `The "options" argument must be of type object.${formatArgTypeReceived(options)}`,
                    );
                }
            }
            const opts = options === undefined ? {} : options;
            const signal = ownOpt(opts, "signal");
            if (signal !== undefined
                && (signal === null || typeof signal !== "object" || typeof signal.addEventListener !== "function")) {
                throw makeNodeError(
                    makeTypeError,
                    "ERR_INVALID_ARG_TYPE",
                    `The "options.signal" property must be an instance of AbortSignal.${formatArgTypeReceived(signal)}`,
                );
            }
            const ref = ownOpt(opts, "ref");
            if (ref !== undefined && typeof ref !== "boolean") {
                throw makeNodeError(
                    makeTypeError,
                    "ERR_INVALID_ARG_TYPE",
                    `The "options.ref" property must be of type boolean.${formatArgTypeReceived(ref)}`,
                );
            }
            return { signal, ref };
        }

        function validatePromiseTimerDelay(delay) {
            if (typeof delay !== "number") {
                throw makeNodeError(
                    makeTypeError,
                    "ERR_INVALID_ARG_TYPE",
                    `The "delay" argument must be of type number.${formatArgTypeReceived(delay)}`,
                );
            }
            return delay;
        }

        function promiseTimeout(delay = 1, value, options) {
            let signal;
            let ref;
            try {
                validatePromiseTimerDelay(delay);
                ({ signal, ref } = validatePromiseTimerOptions(options));
            } catch (err) {
                return bootPromiseReject(err);
            }
            if (signal && signal.aborted) {
                return bootPromiseReject(makeAbortErrorTimer(signal));
            }
            return new NativePromiseCtor((resolve, reject) => {
                let abortSub = null;
                let handle = null;
                try {
                    handle = setTimeoutFn(() => {
                        disposeAbortSub(abortSub);
                        resolve(value);
                    }, delay);
                    if (ref === false) {
                        unrefTimerHandle(handle);
                    }
                    if (signal) {
                        abortSub = addAbortListener(signal, () => {
                            // NTIM-09: dispose even on the abort path.
                            disposeAbortSub(abortSub);
                            clearTimeoutFn(handle);
                            reject(makeAbortErrorTimer(signal));
                        });
                    }
                } catch (err) {
                    if (handle !== null) clearTimeoutFn(handle);
                    disposeAbortSub(abortSub);
                    reject(err);
                }
            });
        }

        function promiseImmediate(value, options) {
            let signal;
            let ref;
            try {
                ({ signal, ref } = validatePromiseTimerOptions(options));
            } catch (err) {
                return bootPromiseReject(err);
            }
            if (signal && signal.aborted) {
                return bootPromiseReject(makeAbortErrorTimer(signal));
            }
            return new NativePromiseCtor((resolve, reject) => {
                let abortSub = null;
                let handle = null;
                try {
                    handle = setImmediateFn(() => {
                        disposeAbortSub(abortSub);
                        resolve(value);
                    });
                    if (ref === false) {
                        unrefTimerHandle(handle);
                    }
                    if (signal) {
                        abortSub = addAbortListener(signal, () => {
                            disposeAbortSub(abortSub);
                            clearImmediateFn(handle);
                            reject(makeAbortErrorTimer(signal));
                        });
                    }
                } catch (err) {
                    if (handle !== null) clearImmediateFn(handle);
                    disposeAbortSub(abortSub);
                    reject(err);
                }
            });
        }

        // NTIM-13: `setInterval` is a lazy async generator — validation and
        // the first host interval happen on the first `next()`, aborted
        // signals reject the pending `next()` and complete the generator,
        // and `throw()`/`return()` (`for await` teardown) work natively.
        async function* promiseInterval(delay = 1, value, options) {
            validatePromiseTimerDelay(delay);
            const { signal, ref } = validatePromiseTimerOptions(options);
            if (signal && signal.aborted) {
                throw makeAbortErrorTimer(signal);
            }
            let closed = false;
            let pendingTicks = 0;
            const waiters = [];
            let abortSub = null;
            let handle = null;
            const close = () => {
                if (closed) return;
                closed = true;
                pendingTicks = 0;
                if (handle !== null) clearIntervalFn(handle);
                if (abortSub) {
                    disposeAbortSub(abortSub);
                    abortSub = null;
                }
            };
            // R3-M2: `try` opens BEFORE arming the interval and the abort
            // subscription (matching promiseTimeout/promiseImmediate), so
            // a throwing `signal.addEventListener` still runs
            // `finally { close(); }` and clears the repeating interval
            // instead of leaking it and hanging the event loop.
            try {
                handle = setIntervalFn(() => {
                    if (closed) return;
                    if (waiters.length > 0) {
                        // SEC-M3: resolve with `undefined`, never an object
                        // whose `then` could be hijacked via `Object.prototype`.
                        bootProtos.arrayShiftIntrinsic(waiters).resolve(undefined);
                    } else {
                        pendingTicks++;
                    }
                }, delay);
                if (ref === false) {
                    unrefTimerHandle(handle);
                }
                if (signal) {
                    abortSub = addAbortListener(signal, () => {
                        // R3-L1: clear the repeating interval FIRST, then
                        // build the abort error (a throwing
                        // `signal.reason` getter falls back to the
                        // caught error) before rejecting waiters.
                        close();
                        let err;
                        try {
                            err = makeAbortErrorTimer(signal);
                        } catch (caught) {
                            err = caught;
                        }
                        while (waiters.length > 0) {
                            bootProtos.arrayShiftIntrinsic(waiters).reject(err);
                        }
                    });
                }
                while (true) {
                    if (signal && signal.aborted) {
                        throw makeAbortErrorTimer(signal);
                    }
                    if (closed) return;
                    if (pendingTicks > 0) {
                        pendingTicks--;
                        yield value;
                        continue;
                    }
                    await new NativePromiseCtor((resolve, reject) => {
                        bootProtos.arrayPushIntrinsic(waiters, { resolve, reject });
                    });
                    // A tick resolved the waiter above; yield its value.
                    yield value;
                }
            } finally {
                close();
            }
        }

        const scheduler = Object.freeze({
            wait(delay = 0, options) {
                return promiseTimeout(delay === 0 ? 1 : delay, undefined, options);
            },
            yield() {
                return promiseImmediate(undefined);
            },
        });

        timersPromisesMod = Object.freeze({
            setTimeout: promiseTimeout,
            setInterval: promiseInterval,
            setImmediate: promiseImmediate,
            scheduler,
        });

        // SEC-M1: honor `blocked_builtins: ["node:timers/promises"]` on
        // both the `timers.promises` property and `util.promisify.custom`
        // (`isBuiltinBlocked` reads the boot-time blocked set populated
        // from `host.blockedBuiltins` on V8 and Lite alike).
        const timersPromisesBlocked = typeof isBuiltinBlocked === "function"
            && isBuiltinBlocked("node:timers/promises");
        if (!timersPromisesBlocked) {
            // NTIM-16: `util.promisify(setTimeout)` / `(setImmediate)` resolve
            // through the promise timers (Node's `promisify.custom`).
            const customPromisifySymbol = Symbol.for("nodejs.util.promisify.custom");
            objectDefineProperty(setTimeoutFn, customPromisifySymbol, {
                __proto__: null,
                value: (delay, value) => promiseTimeout(delay, value),
                writable: true,
                enumerable: false,
                configurable: true,
            });
            objectDefineProperty(setImmediateFn, customPromisifySymbol, {
                __proto__: null,
                value: (value) => promiseImmediate(value),
                writable: true,
                enumerable: false,
                configurable: true,
            });
        }

        // W5-2 follow-up: the coalesced wheel arms a single native wakeup
        // for every live Timeout, so the host active-work list (one
        // `t:<wakeId>` entry) cannot distinguish a second leaked timer
        // from the first. Hand an internal reader to the host (first
        // build wins, non-writable/non-configurable, installed pre-guest
        // during bootstrap like the `vael.internal.nodeTestResult`
        // bridge) that `vael:test` merges into its leak snapshot: `wake`
        // is the single native wakeup id to subtract, `ids` are the stable
        // per-handle work ids of live ref'd wheel timers. This restores
        // the exact pre-wheel identity semantics (clear A + start B is
        // new work). The lazy core must not touch the global object
        // itself, so publication is the host callback's job on both the
        // V8 and Lite hosts. The reader is also attached to `timersMod`
        // below (non-enumerable): on the V8 startup-snapshot path this
        // factory ran at build time against stub hosts, whose
        // delegating registration callback dropped the reader, so the
        // runtime bootstrap re-registers it from `timersMod`.
        const timerWorkIdsReader = () => {
            const ids = { __proto__: null };
            let count = 0;
            for (let i = 0; i < wheelHeapLen; i++) {
                const node = wheelHeap[i];
                if (!node || node.cancelled) continue;
                const handle = node.handle;
                if (!handle || !handle._hasRef) continue;
                const state = weakMapGet(timerPrivateState, handle);
                if (!state || state.node !== node || state.workId === null) continue;
                objectDefineProperty(ids, count, {
                    __proto__: null, value: "w:" + state.workId,
                    writable: true, enumerable: true, configurable: true,
                });
                count++;
            }
            ids.length = count;
            return { __proto__: null, wake: wheelWakeId, ids };
        };
        try {
            if (typeof host.registerTimerWorkIds === "function") {
                host.registerTimerWorkIds(timerWorkIdsReader);
            }
        } catch {
            // Reader is best-effort: timers keep working without it.
        }

        timersMod = {
            setTimeout: setTimeoutFn,
            clearTimeout: clearTimeoutFn,
            setInterval: setIntervalFn,
            clearInterval: clearIntervalFn,
            setImmediate: setImmediateFn,
            clearImmediate: clearImmediateFn,
            promises: timersPromisesBlocked ? undefined : timersPromisesMod,
        };
        objectDefineProperty(timersMod, Symbol.for("vael.internal.timerWorkIds"), {
            __proto__: null,
            value: timerWorkIdsReader,
            writable: false,
            enumerable: false,
            configurable: false,
        });
        Object.freeze(timersMod);
    }
