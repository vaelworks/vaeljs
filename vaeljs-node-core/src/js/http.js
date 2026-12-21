    // -------------------------------------------------------------------------
    // node:http
    // -------------------------------------------------------------------------
    let httpMod = null;
    let attachHttpConnection = null;
    // Boot-captured WeakSet/Set intrinsics (captured before guest code runs):
    // a polluted `WeakSet.prototype.has/add` or `Set.prototype.values`
    // iterator can never forge upgrade ownership or hide live sockets
    // from closeAllConnections().
    const httpTopBootProtos = typeof bootProtos === "object" && bootProtos !== null ? bootProtos : null;
    const httpTopWeakSetCtor = httpTopBootProtos && typeof httpTopBootProtos.NativeWeakSet === "function"
        ? httpTopBootProtos.NativeWeakSet
        : WeakSet;
    const httpTopWeakMapCtor = httpTopBootProtos && typeof httpTopBootProtos.NativeWeakMap === "function"
        ? httpTopBootProtos.NativeWeakMap
        : WeakMap;
    const httpTopWeakSetHas = httpTopBootProtos && typeof httpTopBootProtos.weakSetHasBound === "function"
        ? httpTopBootProtos.weakSetHasBound
        : fnCallBind(WeakSet.prototype.has);
    const httpTopWeakSetAdd = httpTopBootProtos && typeof httpTopBootProtos.weakSetAddBound === "function"
        ? httpTopBootProtos.weakSetAddBound
        : fnCallBind(WeakSet.prototype.add);
    const httpTopSetValues = httpTopBootProtos && typeof httpTopBootProtos.setValuesIntrinsic === "function"
        ? httpTopBootProtos.setValuesIntrinsic
        : fnCallBind(Set.prototype.values);
    const httpTopSetIterNext = httpTopBootProtos && typeof httpTopBootProtos.setIterProtoNext === "function"
        ? httpTopBootProtos.setIterProtoNext
        : null;
    const httpUpgradedSockets = new httpTopWeakSetCtor();
    // Internal transport brand for Agent/HttpsAgent. A mutable public
    // `agent.protocol` label can never turn an HTTP agent into TLS or back.
    const httpAgentTransports = new httpTopWeakMapCtor();

    function httpTopSetForEach(set, fn) {
        if (!set) return;
        if (httpTopSetIterNext !== null) {
            const iter = httpTopSetValues(set);
            for (;;) {
                const step = httpTopSetIterNext(iter);
                if (step.done) break;
                fn(step.value);
            }
            return;
        }
        const iter = httpTopSetValues(set);
        for (;;) {
            const step = iter.next();
            if (step.done) break;
            fn(step.value);
        }
    }

    function closeAllHttpConnections(server) {
        // The transport still accounts for upgraded sockets until they close,
        // but only the upgrade owner may close them.
        httpTopSetForEach(server._connections, (socket) => {
            if (!httpTopWeakSetHas(httpUpgradedSockets, socket)) socket.destroy();
        });
    }

    function closeIdleHttpConnections(server) {
        httpTopSetForEach(server._connections, (socket) => {
            if (socket._httpIdle && !httpTopWeakSetHas(httpUpgradedSockets, socket)) socket.destroy();
        });
    }

    if (typeof host.netTcpConnect === "function" && netMod !== null) {
        const HTTP_MAX_HEADER_SIZE = 16384;
        const HTTP_COALESCE_MAX_BYTES = 64 * 1024;
        const HTTP_MAX_CHUNK_BYTES = 64 * 1024 * 1024;
        const HTTP_MAX_PENDING_PIPELINE_BYTES = 1024 * 1024;
        const HTTP_MAX_PENDING_PIPELINE_CHUNKS = 256;
        // Security-relevant framing/header validators are hand-rolled
        // charCode parsers over boot-captured intrinsics (R2-H1/H3): no
        // live `RegExp.prototype.test`/`exec`, `Math.floor`, `Number`,
        // `String.prototype.charCodeAt`, or `Symbol.match` lookup can
        // disable CRLF, header-name, path, Content-Length,
        // Transfer-Encoding, or chunk-size validation.
        const httpBootProtos = typeof bootProtos === "object" && bootProtos !== null ? bootProtos : null;
        const httpStringSplit = httpBootProtos && typeof httpBootProtos.stringSplitIntrinsic === "function"
            ? httpBootProtos.stringSplitIntrinsic
            : null;
        const httpArrayJoin = httpBootProtos && typeof httpBootProtos.arrayJoinIntrinsic === "function"
            ? httpBootProtos.arrayJoinIntrinsic
            : null;
        const httpNumberCoerce = typeof numberCoerce === "function" ? numberCoerce : Number;
        const httpMapGet = httpBootProtos && typeof httpBootProtos.mapGetIntrinsic === "function"
            ? httpBootProtos.mapGetIntrinsic
            : fnCallBind(Map.prototype.get);
        const httpMapSet = httpBootProtos && typeof httpBootProtos.mapSetIntrinsic === "function"
            ? httpBootProtos.mapSetIntrinsic
            : fnCallBind(Map.prototype.set);
        const httpMapHas = httpBootProtos && typeof httpBootProtos.mapHasIntrinsic === "function"
            ? httpBootProtos.mapHasIntrinsic
            : fnCallBind(Map.prototype.has);
        const httpMapDelete = httpBootProtos && typeof httpBootProtos.mapDeleteIntrinsic === "function"
            ? httpBootProtos.mapDeleteIntrinsic
            : fnCallBind(Map.prototype.delete);
        const httpMapEntries = httpBootProtos && typeof httpBootProtos.mapEntriesIntrinsic === "function"
            ? httpBootProtos.mapEntriesIntrinsic
            : fnCallBind(Map.prototype.entries);
        const httpMapValues = httpBootProtos && typeof httpBootProtos.mapValuesIntrinsic === "function"
            ? httpBootProtos.mapValuesIntrinsic
            : fnCallBind(Map.prototype.values);
        const httpMapSizeGet = httpBootProtos && typeof httpBootProtos.mapSizeGet === "function"
            ? httpBootProtos.mapSizeGet
            : null;
        const httpMapIterNext = httpBootProtos && typeof httpBootProtos.mapIterProtoNext === "function"
            ? httpBootProtos.mapIterProtoNext
            : null;
        const httpArraySliceIntrinsic = httpBootProtos && typeof httpBootProtos.arraySliceIntrinsic === "function"
            ? httpBootProtos.arraySliceIntrinsic
            : fnCallBind(Array.prototype.slice);
        const httpWeakSetCtor = httpBootProtos && typeof httpBootProtos.NativeWeakSet === "function"
            ? httpBootProtos.NativeWeakSet
            : WeakSet;
        const httpWeakSetHas = httpBootProtos && typeof httpBootProtos.weakSetHasBound === "function"
            ? httpBootProtos.weakSetHasBound
            : fnCallBind(WeakSet.prototype.has);
        const httpWeakSetAdd = httpBootProtos && typeof httpBootProtos.weakSetAddBound === "function"
            ? httpBootProtos.weakSetAddBound
            : fnCallBind(WeakSet.prototype.add);
        const httpWeakSetDelete = httpBootProtos && typeof httpBootProtos.weakSetDeleteBound === "function"
            ? httpBootProtos.weakSetDeleteBound
            : fnCallBind(WeakSet.prototype.delete);
        const httpWeakMapDelete = httpBootProtos && typeof httpBootProtos.weakMapDelete === "function"
            ? fnCallBind(httpBootProtos.weakMapDelete)
            : fnCallBind(WeakMap.prototype.delete);
        const httpSetValuesIntrinsic = httpBootProtos && typeof httpBootProtos.setValuesIntrinsic === "function"
            ? httpBootProtos.setValuesIntrinsic
            : fnCallBind(Set.prototype.values);
        const httpSetIterNext = httpBootProtos && typeof httpBootProtos.setIterProtoNext === "function"
            ? httpBootProtos.setIterProtoNext
            : null;
        // Boot-captured free-list removal: live `.shift()`/`.pop()` can
        // be poisoned on Array.prototype (or via a species trick), so
        // FIFO takes the front and LIFO takes the back exclusively
        // through these captured intrinsics.
        const httpArrayShiftIntrinsic = httpBootProtos && typeof httpBootProtos.arrayShiftIntrinsic === "function"
            ? httpBootProtos.arrayShiftIntrinsic
            : fnCallBind(Array.prototype.shift);
        const httpArrayPopIntrinsic = httpBootProtos && typeof httpBootProtos.arrayPop === "function"
            ? httpBootProtos.arrayPop
            : fnCallBind(Array.prototype.pop);

        function httpMapSize(map) {
            if (httpMapSizeGet !== null) {
                try { return httpMapSizeGet(map); } catch { /* fall through */ }
            }
            return map.size;
        }

        function httpMapEntryList(map) {
            const out = [];
            const iter = httpMapEntries(map);
            if (httpMapIterNext !== null) {
                for (;;) {
                    const step = httpMapIterNext(iter);
                    if (step.done) break;
                    out.push(step.value);
                }
            } else {
                for (;;) {
                    const step = iter.next();
                    if (step.done) break;
                    out.push(step.value);
                }
            }
            return out;
        }

        function httpMapValueList(map) {
            const out = [];
            const iter = httpMapValues(map);
            if (httpMapIterNext !== null) {
                for (;;) {
                    const step = httpMapIterNext(iter);
                    if (step.done) break;
                    out.push(step.value);
                }
            } else {
                for (;;) {
                    const step = iter.next();
                    if (step.done) break;
                    out.push(step.value);
                }
            }
            return out;
        }

        function httpSetForEach(set, fn) {
            if (!set) return;
            const iter = httpSetValuesIntrinsic(set);
            if (httpSetIterNext !== null) {
                for (;;) {
                    const step = httpSetIterNext(iter);
                    if (step.done) break;
                    fn(step.value);
                }
            } else {
                for (;;) {
                    const step = iter.next();
                    if (step.done) break;
                    fn(step.value);
                }
            }
        }

        function httpIsTcharCode(code) {
            return (code >= 48 && code <= 57) || (code >= 65 && code <= 90) || (code >= 97 && code <= 122)
                || code === 33 || code === 35 || code === 36 || code === 37 || code === 38 || code === 39
                || code === 42 || code === 43 || code === 45 || code === 46 || code === 94 || code === 95
                || code === 96 || code === 124 || code === 126;
        }

        function httpIsToken(str) {
            if (typeof str !== "string" || str.length === 0) return false;
            for (let i = 0; i < str.length; i++) {
                if (!httpIsTcharCode(bootStringCharCodeAt(str, i))) return false;
            }
            return true;
        }

        function httpHeaderValueInvalid(str) {
            for (let i = 0; i < str.length; i++) {
                const code = bootStringCharCodeAt(str, i);
                if (code <= 8 || (code >= 10 && code <= 31) || code === 127 || code > 255) return true;
            }
            return false;
        }

        function httpPathInvalid(str) {
            if (typeof str !== "string") return true;
            for (let i = 0; i < str.length; i++) {
                const code = bootStringCharCodeAt(str, i);
                if (!((code >= 33 && code <= 126) || (code >= 128 && code <= 255))) return true;
            }
            return false;
        }

        function httpIsDigits(str) {
            if (typeof str !== "string" || str.length === 0) return false;
            for (let i = 0; i < str.length; i++) {
                const code = bootStringCharCodeAt(str, i);
                if (code < 48 || code > 57) return false;
            }
            return true;
        }

        function httpCopyOwnIntoNull(target, source) {
            if (source && typeof source === "object") {
                const keys = objectKeys(source);
                // Every caller passes an `Object.create(null)` target: plain
                // assignment cannot reach a setter/`__proto__` on any
                // prototype chain (there is none), so it is pollution-safe
                // and far cheaper than fresh-descriptor defineProperty.
                // Fall back to defineDataProp for any other target shape.
                const plain = getPrototypeOf(target) === null;
                for (let i = 0; i < keys.length; i++) {
                    if (plain) target[keys[i]] = source[keys[i]];
                    else defineDataProp(target, keys[i], source[keys[i]]);
                }
            }
            return target;
        }

        function httpConnectionHasToken(value, token) {
            if (value === undefined || value === null) return false;
            const text = stringCoerce(value);
            // Fast path: the overwhelmingly common Connection value is a
            // single token ("close" / "keep-alive"); avoid splitting.
            if (stringIndexOf(text, ",") === -1) {
                return stringToLowerCase(httpTrimOws(text)) === token;
            }
            const parts = httpSplit(text, ",");
            for (let i = 0; i < parts.length; i++) {
                if (stringToLowerCase(httpTrimOws(parts[i])) === token) return true;
            }
            return false;
        }

        function httpSplit(str, separator) {
            if (httpStringSplit !== null) return httpStringSplit(str, separator);
            const out = [];
            let start = 0;
            for (;;) {
                const idx = stringIndexOf(str, separator, start);
                if (idx === -1) {
                    out.push(stringSlice(str, start));
                    return out;
                }
                out.push(stringSlice(str, start, idx));
                start = idx + separator.length;
            }
        }

        function httpJoin(parts, separator) {
            if (httpArrayJoin !== null) return httpArrayJoin(parts, separator);
            let out = "";
            for (let i = 0; i < parts.length; i++) {
                if (i > 0) out += separator;
                out += parts[i];
            }
            return out;
        }

        // RFC 9110 OWS only: SP / HTAB. Never NBSP, VT, FF, CR, or LF —
        // those bytes must survive trimming and fail framing validation.
        function httpTrimOws(value) {
            let start = 0;
            let end = value.length;
            while (start < end && (bootStringCharCodeAt(value, start) === 32 || bootStringCharCodeAt(value, start) === 9)) start++;
            while (end > start && (bootStringCharCodeAt(value, end - 1) === 32 || bootStringCharCodeAt(value, end - 1) === 9)) end--;
            return stringSlice(value, start, end);
        }

        function httpToHexLower(value) {
            if (value === 0) return "0";
            let out = "";
            let n = value;
            while (n > 0) {
                const digit = n % 16;
                out = stringFromCharCode(digit < 10 ? 48 + digit : 87 + digit) + out;
                n = mathFloor(n / 16);
            }
            return out;
        }

        function httpContains(haystack, needle) {
            return stringIndexOf(haystack, needle) !== -1;
        }

        function httpStripBrackets(hostValue) {
            const text = stringCoerce(hostValue);
            if (text.length >= 2 && bootStringCharCodeAt(text, 0) === 91 && bootStringCharCodeAt(text, text.length - 1) === 93) {
                return stringSlice(text, 1, text.length - 1);
            }
            return text;
        }

        function httpFormatHostHeader(hostValue, portValue, protocolValue) {
            const bare = httpStripBrackets(hostValue);
            const authority = httpContains(bare, ":") ? `[${bare}]` : bare;
            const isDefaultPort = (protocolValue === "http:" && portValue === 80)
                || (protocolValue === "https:" && portValue === 443);
            return isDefaultPort ? authority : `${authority}:${portValue}`;
        }

        // HTTP-date strings repeat once per second; cache by whole second
        // instead of formatting a fresh Date for every response (NHTTP-13).
        let httpDateCacheSecond = -1;
        let httpDateCacheText = "";
        function httpDateString() {
            const nowMs = Date.now();
            const second = mathFloor(nowMs / 1000);
            if (second !== httpDateCacheSecond) {
                httpDateCacheSecond = second;
                httpDateCacheText = new Date(nowMs).toUTCString();
            }
            return httpDateCacheText;
        }

        function latin1HeadBytes(text) {
            // HTTP heads are virtually always pure ASCII: encode those
            // directly in JS (byte == char code) and skip the Rust
            // `bufferDecode` crossing + its intermediate allocation on
            // every request/response. Single pass: fill while scanning,
            // falling back to the exact latin1 encode on any byte >= 0x80.
            const out = new makeUint8Array(text.length);
            for (let i = 0; i < text.length; i++) {
                const code = bootStringCharCodeAt(text, i);
                if (code >= 128) return host.bufferDecode(text, "latin1");
                out[i] = code;
            }
            return out;
        }

        // Fast latin1 decode of `bytes[start..end)` in pure JS (byte ==
        // code point U+00xx for every byte, so this is exact latin1
        // semantics, not ASCII masking). Bounded to short heads; larger
        // inputs fall back to the host `bufferEncode` crossing unchanged.
        const HTTP_DECODE_FAST_MAX = 2048;
        function latin1DecodeFast(bytes, start, end) {
            const len = end - start;
            if (len <= 0) return "";
            if (len > HTTP_DECODE_FAST_MAX) {
                return host.bufferEncode(uint8ViewSlice(bytes, start, end), "latin1");
            }
            // Direct 16-argument `String.fromCharCode` calls joined at the
            // end: fastest on both engines (single `apply` over the whole
            // head is markedly slower under QuickJS; per-char concat is
            // quadratic there).
            const parts = [];
            let i = 0;
            for (; i + 16 <= len; i += 16) {
                const o = start + i;
                parts.push(stringFromCharCode(
                    bytes[o], bytes[o + 1], bytes[o + 2], bytes[o + 3],
                    bytes[o + 4], bytes[o + 5], bytes[o + 6], bytes[o + 7],
                    bytes[o + 8], bytes[o + 9], bytes[o + 10], bytes[o + 11],
                    bytes[o + 12], bytes[o + 13], bytes[o + 14], bytes[o + 15],
                ));
            }
            if (i < len) {
                const codes = new Array(len - i);
                for (let j = 0; j < codes.length; j++) codes[j] = bytes[start + i + j];
                parts.push(reflectApplyIntrinsic(stringFromCharCode, null, codes));
            }
            return httpJoin(parts, "");
        }

        // Fast string->bytes for short bodies on the response/request hot
        // path. Exactness: for "utf8" a string whose code units are all
        // < 0x80 encodes byte-identically in pure JS; for "latin1" code
        // units <= 0xFF encode identity (`& 0xFF`). Anything else (other
        // encodings, longer strings, non-ASCII/non-latin1) delegates to
        // the shared `toBytes` unchanged.
        function httpBodyBytesFast(text, encoding) {
            if (typeof text !== "string" || text.length > HTTP_DECODE_FAST_MAX) return null;
            if (encoding === "utf8" || encoding === "utf-8") {
                const out = new makeUint8Array(text.length);
                for (let i = 0; i < text.length; i++) {
                    const code = bootStringCharCodeAt(text, i);
                    if (code >= 128) return null;
                    out[i] = code;
                }
                return out;
            }
            if (encoding === "latin1" || encoding === "latin-1" || encoding === "binary") {
                const out = new makeUint8Array(text.length);
                for (let i = 0; i < text.length; i++) {
                    const code = bootStringCharCodeAt(text, i);
                    if (code > 255) return null;
                    out[i] = code;
                }
                return out;
            }
            return null;
        }

        // Allocation-free length probe backing `httpBodyBytesFast`: the
        // exact byte length, or -1 when the fast path does not apply.
        function httpBodyFastLength(text, encoding) {
            if (typeof text !== "string" || text.length > HTTP_DECODE_FAST_MAX) return -1;
            if (encoding === "utf8" || encoding === "utf-8") {
                for (let i = 0; i < text.length; i++) {
                    if (bootStringCharCodeAt(text, i) >= 128) return -1;
                }
                return text.length;
            }
            if (encoding === "latin1" || encoding === "latin-1" || encoding === "binary") {
                for (let i = 0; i < text.length; i++) {
                    if (bootStringCharCodeAt(text, i) > 255) return -1;
                }
                return text.length;
            }
            return -1;
        }

        function httpToBytes(chunk, encoding) {
            if (typeof chunk === "string") {
                const fast = httpBodyBytesFast(chunk, encoding || "utf8");
                if (fast !== null) return fast;
            }
            return toBytes(chunk, encoding || "utf8");
        }

        // Coarse sweep timers (W2-3): one unref'd interval per server/agent
        // replaces per-request/per-socket setTimeout+unref+clearTimeout
        // churn for timeouts >= 1000 ms. Entries carry a plain numeric
        // deadline and a `check(now)` that fires once the deadline passes.
        // Shorter timeouts and one-off timers keep exact setTimeout arming,
        // preserving sub-second timing precision (and existing tests).
        // Deadlines use the host monotonic clock (`processHrtimeMs`, falling
        // back to `processHrtimeNanos`), never wall-clock `Date.now()`:
        // a system-clock step must not fire every deadline early or stall
        // them indefinitely. Both host functions are registered by the
        // core and lite hosts alongside the net transport gated above.
        // Captured once at init: httpMonotonicNowMs() must never re-read
        // host properties on every call.
        const httpHrtimeMsFn = typeof host.processHrtimeMs === "function"
            ? host.processHrtimeMs
            : null;
        const httpHrtimeNanosFn = typeof host.processHrtimeNanos === "function"
            ? host.processHrtimeNanos
            : null;
        const httpReflectApply = typeof reflectApplyIntrinsic === "function"
            ? reflectApplyIntrinsic
            : Reflect.apply;
        function httpMonotonicNowMs() {
            if (httpHrtimeMsFn !== null) return httpReflectApply(httpHrtimeMsFn, host, []);
            return httpNumberCoerce(httpReflectApply(httpHrtimeNanosFn, host, [])) / 1e6;
        }
        const httpSweepStates = new makeWeakMap();
        function httpSweepIntervalFor(ms) {
            return ms >= 2000 ? 500 : 250;
        }
        function httpSweepEnsureTimer(state, intervalMs) {
            if (timersMod === null || typeof timersMod.setInterval !== "function") return false;
            if (state.timer !== null && intervalMs >= state.intervalMs) return true;
            if (state.timer !== null) timersMod.clearInterval(state.timer);
            state.intervalMs = intervalMs;
            state.timer = timersMod.setInterval(() => {
                const now = httpMonotonicNowMs();
                // Manual copy: `Array.prototype.slice` consults
                // `Array[Symbol.species]`, so a guest-poisoned species
                // getter would throw inside this timer callback. The
                // snapshot keeps `check` callbacks that unregister
                // themselves from mutating the list being iterated.
                const snapshot = [];
                for (let i = 0; i < state.entries.length; i++) defineDataProp(snapshot, i, state.entries[i]);
                for (let i = 0; i < snapshot.length; i++) snapshot[i].check(now);
                if (state.entries.length === 0 && state.timer !== null) {
                    timersMod.clearInterval(state.timer);
                    state.timer = null;
                    state.intervalMs = 0;
                }
            }, intervalMs);
            if (state.timer && typeof state.timer.unref === "function") state.timer.unref();
            return true;
        }
        function httpSweepRegister(owner, entry, intervalMs) {
            let state = weakMapGet(httpSweepStates, owner);
            if (state === undefined || state === null) {
                state = { timer: null, intervalMs: 0, entries: [] };
                weakMapSet(httpSweepStates, owner, state);
            }
            // O(1) re-register: the owner back-pointer makes the common
            // "already registered in this state" case scan-free.
            if (entry._httpSweepOwner !== state) {
                entry._httpSweepOwner = state;
                // defineDataProp, not `.push`: a guest-poisoned
                // `Array.prototype.push` must not break registration.
                defineDataProp(state.entries, state.entries.length, entry);
                entry._httpSweepIndex = state.entries.length - 1;
            }
            return httpSweepEnsureTimer(state, intervalMs);
        }
        function httpSweepUnregister(owner, entry) {
            const state = weakMapGet(httpSweepStates, owner);
            if (state === undefined || state === null) return;
            if (entry._httpSweepOwner === state) {
                entry._httpSweepOwner = null;
                // O(1) swap-remove via the index recorded at registration
                // (entry order is registration order, which no deadline
                // depends on; the timer iterates a snapshot copy).
                // Falls back to the linear scan if the index is stale.
                const idx = entry._httpSweepIndex;
                entry._httpSweepIndex = -1;
                if (typeof idx === "number" && idx >= 0 && idx < state.entries.length && state.entries[idx] === entry) {
                    const lastIdx = state.entries.length - 1;
                    const last = state.entries[lastIdx];
                    if (last !== entry) {
                        defineDataProp(state.entries, idx, last);
                        last._httpSweepIndex = idx;
                    }
                    state.entries.length = lastIdx;
                } else {
                    for (let i = 0; i < state.entries.length; i++) {
                        if (state.entries[i] === entry) {
                            // Manual shift: `.splice` consults
                            // `Array[Symbol.species]` (guest-poisonable).
                            for (let j = i + 1; j < state.entries.length; j++) {
                                defineDataProp(state.entries, j - 1, state.entries[j]);
                                state.entries[j - 1]._httpSweepIndex = j - 1;
                            }
                            state.entries.length -= 1;
                            break;
                        }
                    }
                }
            }
            // Do NOT clearInterval here: with c=16 keep-alive sockets all
            // in flight, entries drain to 0 between bursts and the next
            // response would pay clearInterval+setInterval+unref churn.
            // The (unref'd, so it never pins process exit) interval stays
            // armed until the next tick observes the empty set and tears
            // itself down, or httpSweepStop runs on owner close/destroy.
        }
        function httpSweepStop(owner) {
            const state = weakMapGet(httpSweepStates, owner);
            if (state === undefined || state === null) return;
            if (state.timer !== null && timersMod !== null) timersMod.clearInterval(state.timer);
            state.timer = null;
            state.intervalMs = 0;
            for (let i = 0; i < state.entries.length; i++) {
                if (state.entries[i]._httpSweepOwner === state) {
                    state.entries[i]._httpSweepOwner = null;
                    state.entries[i]._httpSweepIndex = -1;
                }
            }
            state.entries.length = 0;
        }

        // Strict RFC 9112 chunk-size line parser over raw bytes (the
        // terminating CRLF is already stripped by the caller):
        //   chunk-size [ chunk-ext ] ; chunk-size = 1*HEXDIG (no OWS),
        //   chunk-ext = *( BWS ";" BWS chunk-ext-name
        //                    [ BWS "=" BWS ( token / quoted-string ) ] )
        // BWS is OWS (SP / HTAB) only. CTLs (other than HTAB inside a
        // quoted-string / quoted-pair), DEL, and bytes > 0x7E outside a
        // quoted-string (obs-text is quoted-string-only) are rejected.
        // Returns the chunk size, or -1 on any violation.
        function httpParseChunkSizeLine(bytes) {
            const len = bytes.length;
            let semi = -1;
            for (let i = 0; i < len; i++) {
                if (bytes[i] === 59) { semi = i; break; }
            }
            let hexEnd = semi === -1 ? len : semi;
            if (semi !== -1) {
                while (hexEnd > 0 && (bytes[hexEnd - 1] === 32 || bytes[hexEnd - 1] === 9)) hexEnd--;
            }
            if (hexEnd === 0 || hexEnd > 12) return -1;
            let size = 0;
            for (let i = 0; i < hexEnd; i++) {
                const c = bytes[i];
                let digit = -1;
                if (c >= 48 && c <= 57) digit = c - 48;
                else if (c >= 65 && c <= 70) digit = c - 55;
                else if (c >= 97 && c <= 102) digit = c - 87;
                else return -1;
                size = size * 16 + digit;
            }
            if (semi === -1) return size;
            let i = semi;
            while (i < len) {
                while (i < len && (bytes[i] === 32 || bytes[i] === 9)) i++;
                if (i >= len || bytes[i] !== 59) return -1;
                i++;
                while (i < len && (bytes[i] === 32 || bytes[i] === 9)) i++;
                const nameStart = i;
                while (i < len && httpIsTcharCode(bytes[i])) i++;
                if (i === nameStart) return -1;
                {
                    const nameWsStart = i;
                    while (i < len && (bytes[i] === 32 || bytes[i] === 9)) i++;
                    // BWS after a chunk-ext name is only valid before
                    // "=" or ";": trailing OWS at end-of-line (e.g.
                    // "1;x \r\n") is rejected, never silently accepted.
                    if (i > nameWsStart && (i >= len || (bytes[i] !== 61 && bytes[i] !== 59))) return -1;
                }
                if (i < len && bytes[i] === 61) {
                    i++;
                    while (i < len && (bytes[i] === 32 || bytes[i] === 9)) i++;
                    if (i >= len) return -1;
                    if (bytes[i] === 34) {
                        i++;
                        let closed = false;
                        while (i < len) {
                            const c = bytes[i++];
                            if (c === 34) { closed = true; break; }
                            if (c === 92) {
                                if (i >= len) return -1;
                                const nc = bytes[i++];
                                if (!(nc === 9 || nc === 32 || (nc >= 33 && nc <= 126) || nc >= 128)) return -1;
                            } else if (c === 9 || c === 32 || c === 33 || (c >= 35 && c <= 91) || (c >= 93 && c <= 126) || c >= 128) {
                                // qdtext (incl. obs-text)
                            } else {
                                return -1;
                            }
                        }
                        if (!closed) return -1;
                    } else {
                        const valueStart = i;
                        while (i < len && httpIsTcharCode(bytes[i])) i++;
                        if (i === valueStart) return -1;
                    }
                    {
                        const valueWsStart = i;
                        while (i < len && (bytes[i] === 32 || bytes[i] === 9)) i++;
                        // BWS after a chunk-ext value is only valid
                        // before ";": trailing OWS at end-of-line
                        // (e.g. "1;x=y \r\n") is rejected.
                        if (i > valueWsStart && (i >= len || bytes[i] !== 59)) return -1;
                    }
                }
            }
            return size;
        }

        // Strict request-line parser: token SP target SP version with
        // exactly single SP separators, a VCHAR-only target, and a
        // single-digit HTTP/1.0 or HTTP/1.1 version (no HTTP/01.1).
        function httpParseRequestLine(line) {
            const sp1 = stringIndexOf(line, " ", 0);
            if (sp1 <= 0) return null;
            const sp2 = stringIndexOf(line, " ", sp1 + 1);
            if (sp2 === -1) return null;
            if (stringIndexOf(line, " ", sp2 + 1) !== -1) return null;
            const method = stringSlice(line, 0, sp1);
            if (!httpIsToken(method)) return null;
            const target = stringSlice(line, sp1 + 1, sp2);
            if (target.length === 0) return null;
            for (let i = 0; i < target.length; i++) {
                const code = bootStringCharCodeAt(target, i);
                if (code < 33 || code > 126) return null;
            }
            const version = stringSlice(line, sp2 + 1);
            if (version === "HTTP/1.0") return { method, target, major: 1, minor: 0 };
            if (version === "HTTP/1.1") return { method, target, major: 1, minor: 1 };
            return null;
        }

        // Response status-line parser: HTTP/digits.digits SP 3digits
        // [SP reason], reason free of CR/LF/NUL.
        function httpParseStatusLine(line) {
            if (!stringStartsWith(line, "HTTP/")) return null;
            let i = 5;
            const majorStart = i;
            while (i < line.length) {
                const code = bootStringCharCodeAt(line, i);
                if (code < 48 || code > 57) break;
                i++;
            }
            if (i === majorStart) return null;
            const major = stringSlice(line, majorStart, i);
            // Exact single-digit HTTP/1.x only, matching the request
            // line: HTTP/01.1, HTTP/1.01, HTTP/2.0 are all rejected.
            if (i - majorStart !== 1 || major !== "1") return null;
            if (i >= line.length || bootStringCharCodeAt(line, i) !== 46) return null;
            i++;
            const minorStart = i;
            while (i < line.length) {
                const code = bootStringCharCodeAt(line, i);
                if (code < 48 || code > 57) break;
                i++;
            }
            if (i === minorStart) return null;
            const minor = stringSlice(line, minorStart, i);
            if (i - minorStart !== 1 || (minor !== "0" && minor !== "1")) return null;
            if (i >= line.length || bootStringCharCodeAt(line, i) !== 32) return null;
            i++;
            if (i + 3 > line.length) return null;
            let statusCode = 0;
            for (let j = 0; j < 3; j++) {
                const code = bootStringCharCodeAt(line, i + j);
                if (code < 48 || code > 57) return null;
                statusCode = statusCode * 10 + (code - 48);
            }
            i += 3;
            let reason = "";
            if (i < line.length) {
                if (bootStringCharCodeAt(line, i) !== 32) return null;
                i++;
                reason = stringSlice(line, i);
                for (let j = 0; j < reason.length; j++) {
                    const code = bootStringCharCodeAt(reason, j);
                    if (code === 0 || code === 10 || code === 13) return null;
                }
            }
            return { major, minor, statusCode, reason };
        }

        const HTTP_METHODS = objectFreeze([
            "ACL",
            "BIND",
            "CHECKOUT",
            "CONNECT",
            "COPY",
            "DELETE",
            "GET",
            "HEAD",
            "LINK",
            "LOCK",
            "M-SEARCH",
            "MERGE",
            "MKACTIVITY",
            "MKCALENDAR",
            "MKCOL",
            "MOVE",
            "NOTIFY",
            "OPTIONS",
            "PATCH",
            "POST",
            "PROPFIND",
            "PROPPATCH",
            "PURGE",
            "PUT",
            "QUERY",
            "REBIND",
            "REPORT",
            "SEARCH",
            "SOURCE",
            "SUBSCRIBE",
            "TRACE",
            "UNBIND",
            "UNLINK",
            "UNLOCK",
            "UNSUBSCRIBE",
        ]);

        const HTTP_STATUS_CODES = objectFreeze({
            100: "Continue",
            101: "Switching Protocols",
            102: "Processing",
            103: "Early Hints",
            200: "OK",
            201: "Created",
            202: "Accepted",
            203: "Non-Authoritative Information",
            204: "No Content",
            205: "Reset Content",
            206: "Partial Content",
            207: "Multi-Status",
            208: "Already Reported",
            226: "IM Used",
            300: "Multiple Choices",
            301: "Moved Permanently",
            302: "Found",
            303: "See Other",
            304: "Not Modified",
            305: "Use Proxy",
            307: "Temporary Redirect",
            308: "Permanent Redirect",
            400: "Bad Request",
            401: "Unauthorized",
            402: "Payment Required",
            403: "Forbidden",
            404: "Not Found",
            405: "Method Not Allowed",
            406: "Not Acceptable",
            407: "Proxy Authentication Required",
            408: "Request Timeout",
            409: "Conflict",
            410: "Gone",
            411: "Length Required",
            412: "Precondition Failed",
            413: "Payload Too Large",
            414: "URI Too Long",
            415: "Unsupported Media Type",
            416: "Range Not Satisfiable",
            417: "Expectation Failed",
            418: "I'm a Teapot",
            421: "Misdirected Request",
            422: "Unprocessable Entity",
            423: "Locked",
            424: "Failed Dependency",
            425: "Too Early",
            426: "Upgrade Required",
            428: "Precondition Required",
            429: "Too Many Requests",
            431: "Request Header Fields Too Large",
            451: "Unavailable For Legal Reasons",
            500: "Internal Server Error",
            501: "Not Implemented",
            502: "Bad Gateway",
            503: "Service Unavailable",
            504: "Gateway Timeout",
            505: "HTTP Version Not Supported",
            506: "Variant Also Negotiates",
            507: "Insufficient Storage",
            508: "Loop Detected",
            510: "Not Extended",
            511: "Network Authentication Required",
        });

        // Pre-formatted default status lines ("HTTP/1.1 200 OK\r\n") for
        // the common no-custom-statusMessage case, keyed by status code
        // on a null-prototype object. Only consulted when
        // `statusMessage === undefined`, i.e. the reason phrase comes
        // from the frozen HTTP_STATUS_CODES map and needs no validation.
        const httpStatusLineCache = objectCreate(null);

        function validateHeaderNameFn(name, label = "Header name") {
            if (!httpIsToken(name)) {
                throw makeNodeError(
                    makeTypeError,
                    "ERR_INVALID_HTTP_TOKEN",
                    `${label} must be a valid HTTP token`,
                );
            }
        }

        function stringifyHeaderScalarFn(name, value) {
            if (value === undefined) {
                throw makeNodeError(
                    makeTypeError,
                    "ERR_HTTP_INVALID_HEADER_VALUE",
                    `Invalid value "undefined" for header "${name}"`,
                );
            }
            const str = stringCoerce(value);
            if (httpHeaderValueInvalid(str)) {
                throw makeNodeError(
                    makeTypeError,
                    "ERR_INVALID_CHAR",
                    `Invalid character in header content ["${name}"]`,
                );
            }
            return str;
        }

        function stringifyHeaderValueFn(name, value) {
            if (arrayIsArray(value)) {
                const out = new Array(value.length);
                for (let i = 0; i < value.length; i++) {
                    // Header arrays are flat: coerce every element (including a
                    // nested array) to one validated primitive string so
                    // getHeader() can never expose nested mutable arrays.
                    out[i] = stringifyHeaderScalarFn(name, value[i]);
                }
                return out;
            }
            return stringifyHeaderScalarFn(name, value);
        }

        function validateHeaderValueFn(name, value) {
            stringifyHeaderValueFn(name, value);
        }

        // Accumulates incoming header bytes in a single geometrically growing
        // bounded scratch buffer (or keeps a zero-copy view when the first
        // chunk already contains `\r\n\r\n`). The `\r\n\r\n` terminator is
        // tracked across chunk boundaries with a 4-state automaton within
        // HTTP_MAX_HEADER_SIZE; any bytes arriving after `\r\n\r\n` are
        // preserved in arrival order in `pendingChunks` within bounded
        // pending-pipeline limits without touching `scratch`.
        function createHeaderAccumulator({ enforcePendingCap = false, maxHeaderSize = HTTP_MAX_HEADER_SIZE } = {}) {
            const headerCap = numberIsInteger(maxHeaderSize) && maxHeaderSize > 0
                ? mathMin(maxHeaderSize, 1024 * 1024)
                : HTTP_MAX_HEADER_SIZE;
            let scratch = new makeUint8Array(256);
            let fast = null;
            let length = 0;
            let state = 0;
            let end = -1;
            let pendingChunks = [];
            let pendingBytes = 0;
            let pendingChunkCount = 0;
            let pendingOverflow = false;

            function appendScratch(src) {
                const needed = length + src.length;
                if (needed > scratch.length) {
                    let capacity = scratch.length;
                    while (capacity < needed) {
                        capacity = mathMin(headerCap, capacity * 2);
                    }
                    const grown = new makeUint8Array(capacity);
                    typedArraySet(grown, uint8ViewSlice(scratch, 0, length));
                    scratch = grown;
                }
                typedArraySet(scratch, src, length);
            }

            return {
                get maxHeaderSize() {
                    return headerCap;
                },
                get length() {
                    return length;
                },
                // Offset of the final LF in the terminator, or -1 while incomplete.
                get end() {
                    return end;
                },
                get pendingBytes() {
                    return pendingBytes;
                },
                get pendingChunks() {
                    return pendingChunkCount;
                },
                get pendingOverflow() {
                    return pendingOverflow;
                },
                reset() {
                    // Reuse the scratch buffer across requests on this
                    // connection (grown lazily by appendScratch); only the
                    // logical length/state reset, never a fresh 256B alloc.
                    fast = null;
                    pendingChunks = [];
                    pendingBytes = 0;
                    pendingChunkCount = 0;
                    pendingOverflow = false;
                    length = 0;
                    state = 0;
                    end = -1;
                },
                push(bytes) {
                    if (!bytes || bytes.length === 0 || pendingOverflow) return;
                    if (end >= 0) {
                        if (
                            enforcePendingCap &&
                            (pendingBytes + bytes.length > HTTP_MAX_PENDING_PIPELINE_BYTES ||
                                pendingChunkCount + 1 > HTTP_MAX_PENDING_PIPELINE_CHUNKS)
                        ) {
                            pendingOverflow = true;
                            return;
                        }
                        pendingChunks.push(bytes);
                        pendingBytes += bytes.length;
                        pendingChunkCount += 1;
                        length += bytes.length;
                        return;
                    }
                    const base = length;
                    if (base === 0) {
                        const scanCap = mathMin(bytes.length, headerCap);
                        let j = -1;
                        if (typeof typedArrayIndexOf === "function") {
                            // Native memchr-style scan for CR, then verify
                            // the CRLFCRLF terminator at cr..cr+3.
                            let from = 3;
                            for (;;) {
                                const cr = typedArrayIndexOf(bytes, 13, from);
                                if (cr === -1 || cr + 3 >= scanCap) break;
                                if (bytes[cr + 1] === 10 && bytes[cr + 2] === 13 && bytes[cr + 3] === 10) { j = cr + 3; break; }
                                from = cr + 1;
                            }
                        } else {
                            for (let k = 3; k < scanCap; k++) {
                                if (bytes[k - 3] === 13 && bytes[k - 2] === 10 && bytes[k - 1] === 13 && bytes[k] === 10) { j = k; break; }
                            }
                        }
                        if (j !== -1) {
                            {
                                const tailLen = bytes.length - (j + 1);
                                if (enforcePendingCap && tailLen > HTTP_MAX_PENDING_PIPELINE_BYTES) {
                                    // Copy only the head bytes so an oversized post-delimiter tail is not retained.
                                    appendScratch(uint8ViewSlice(bytes, 0, j + 1));
                                    end = j;
                                    length = j + 1;
                                    pendingOverflow = true;
                                    return;
                                }
                                fast = bytes;
                                length = bytes.length;
                                end = j;
                                pendingBytes = tailLen;
                                pendingChunkCount = tailLen > 0 ? 1 : 0;
                                return;
                            }
                        }
                    }
                    const scanLength = mathMin(bytes.length, headerCap - base);
                    let st = state;
                    for (let i = 0; i < scanLength; i++) {
                        const b = bytes[i];
                        if (st === 0) {
                            if (b === 13) st = 1;
                        } else if (st === 1) {
                            st = b === 10 ? 2 : (b === 13 ? 1 : 0);
                        } else if (st === 2) {
                            st = b === 13 ? 3 : 0;
                        } else if (b === 10) {
                            end = base + i;
                            appendScratch(uint8ViewSlice(bytes, 0, i + 1));
                            const tailLen = bytes.length - (i + 1);
                            if (tailLen > 0) {
                                if (enforcePendingCap && tailLen > HTTP_MAX_PENDING_PIPELINE_BYTES) {
                                    pendingOverflow = true;
                                    length = base + i + 1;
                                    state = st;
                                    return;
                                }
                                pendingChunks.push(uint8ViewSlice(bytes, i + 1));
                                pendingBytes = tailLen;
                                pendingChunkCount = 1;
                            }
                            length = base + bytes.length;
                            state = st;
                            return;
                        } else {
                            st = b === 13 ? 1 : 0;
                        }
                    }
                    state = st;
                    if (base + bytes.length > headerCap) {
                        // Overflowed header cap without terminator; keep scratch bounded
                        // and expose total length > headerCap for rejection.
                        length = base + bytes.length;
                        return;
                    }
                    appendScratch(bytes);
                    length = base + bytes.length;
                },
                join() {
                    if (end < 0) {
                        return uint8ViewSlice(scratch, 0, mathMin(length, headerCap));
                    }
                    let tailLength = 0;
                    for (let i = 0; i < pendingChunks.length; i++) {
                        tailLength += pendingChunks[i].length;
                    }
                    if (fast !== null) {
                        if (tailLength === 0) return fast;
                        const result = new makeUint8Array(fast.length + tailLength);
                        typedArraySet(result, fast, 0);
                        let offset = fast.length;
                        for (let i = 0; i < pendingChunks.length; i++) {
                            typedArraySet(result, pendingChunks[i], offset);
                            offset += pendingChunks[i].length;
                        }
                        return result;
                    }
                    const headLength = end + 1;
                    if (tailLength === 0) return uint8ViewSlice(scratch, 0, headLength);
                    const result = new makeUint8Array(headLength + tailLength);
                    typedArraySet(result, uint8ViewSlice(scratch, 0, headLength), 0);
                    let offset = headLength;
                    for (let i = 0; i < pendingChunks.length; i++) {
                        typedArraySet(result, pendingChunks[i], offset);
                        offset += pendingChunks[i].length;
                    }
                    return result;
                },
            };
        }

        function isHeaderOverflow(header) {
            const cap = header.maxHeaderSize || HTTP_MAX_HEADER_SIZE;
            return (header.end < 0 && header.length > cap) ||
                header.end + 1 > cap;
        }

        // Concatenates a latin1 head/prefix string, a body, and an optional
        // latin1 suffix into one buffer so a response or request crosses the
        // host boundary with a single socket write.
        function coalesceLatin1Write(headText, bodyBytes, tailText) {
            const bodyLen = bodyBytes === null ? 0 : bodyBytes.length;
            const tailLen = tailText ? tailText.length : 0;
            const total = headText.length + bodyLen + tailLen;
            if (total > HTTP_COALESCE_MAX_BYTES) return null;
            // Fast path (virtually every HTTP head + CRLF tail): when both
            // texts are pure ASCII, encode them straight into the single
            // output buffer — no `bufferDecode` Rust crossings and no
            // intermediate head/tail Uint8Array copies.
            // Single encoding pass: copy head/body/tail straight into the
            // output while scanning for non-ASCII; only a non-ASCII head
            // or tail discards the buffer and takes the exact fallback.
            {
                const out = new makeUint8Array(total);
                let off = 0;
                let ascii = true;
                for (let i = 0; i < headText.length; i++) {
                    const code = bootStringCharCodeAt(headText, i);
                    if (code >= 128) { ascii = false; break; }
                    out[off] = code;
                    off++;
                }
                if (ascii) {
                    if (bodyLen > 0) {
                        typedArraySet(out, bodyBytes, off);
                        off += bodyLen;
                    }
                    if (tailText) {
                        for (let i = 0; i < tailText.length; i++) {
                            const code = bootStringCharCodeAt(tailText, i);
                            if (code >= 128) { ascii = false; break; }
                            out[off] = code;
                            off++;
                        }
                    }
                }
                if (ascii) return out;
            }
            const headBytes = host.bufferDecode(headText, "latin1");
            const tailBytes = tailText ? host.bufferDecode(tailText, "latin1") : null;
            const fallbackTotal = headBytes.length + bodyLen + (tailBytes === null ? 0 : tailBytes.length);
            if (fallbackTotal > HTTP_COALESCE_MAX_BYTES) return null;
            const out = new makeUint8Array(fallbackTotal);
            let off = 0;
            typedArraySet(out, headBytes, off);
            off += headBytes.length;
            if (bodyLen > 0) {
                typedArraySet(out, bodyBytes, off);
                off += bodyLen;
            }
            if (tailBytes !== null) typedArraySet(out, tailBytes, off);
            return out;
        }

        function parseRawHeaderLines(headerLines, startIndex = 0) {
            const headers = objectCreate(null);
            const rawHeaders = [];
            const headersDistinct = objectCreate(null);
            let duplicateContentLength = false;
            for (let i = startIndex; i < headerLines.length; i++) {
                const line = headerLines[i];
                const colon = stringIndexOf(line, ":");
                if (colon <= 0) {
                    throw makeNodeError(makeError, "HPE_INVALID_HEADER_TOKEN", "Malformed HTTP header line");
                }
                // Folded validation (W4-3): name-token and value-invalid
                // scans run over the line itself, exactly as
                // validateHeaderNameFn/validateHeaderValueFn would scan the
                // sliced name/trimmed value, with identical error codes.
                for (let j = 0; j < colon; j++) {
                    if (!httpIsTcharCode(bootStringCharCodeAt(line, j))) {
                        throw makeNodeError(
                            makeTypeError,
                            "ERR_INVALID_HTTP_TOKEN",
                            "Header name must be a valid HTTP token",
                        );
                    }
                }
                const rawName = stringSlice(line, 0, colon);
                let valueStart = colon + 1;
                let valueEnd = line.length;
                while (valueStart < valueEnd && (bootStringCharCodeAt(line, valueStart) === 32 || bootStringCharCodeAt(line, valueStart) === 9)) {
                    valueStart++;
                }
                while (valueEnd > valueStart && (bootStringCharCodeAt(line, valueEnd - 1) === 32 || bootStringCharCodeAt(line, valueEnd - 1) === 9)) {
                    valueEnd--;
                }
                for (let j = valueStart; j < valueEnd; j++) {
                    const code = bootStringCharCodeAt(line, j);
                    if (code <= 8 || (code >= 10 && code <= 31) || code === 127 || code > 255) {
                        throw makeNodeError(
                            makeTypeError,
                            "ERR_INVALID_CHAR",
                            `Invalid character in header content ["${rawName}"]`,
                        );
                    }
                }
                const rawVal = stringSlice(line, valueStart, valueEnd);

                rawHeaders.push(rawName, rawVal);
                const lower = stringToLowerCase(rawName);
                // `headers`/`headersDistinct` are `Object.create(null)`:
                // plain assignment has no prototype setter chain to reach
                // (including for a literal "__proto__" header name), so it
                // is pollution-safe without fresh-descriptor defineProperty.
                // Direct indexing is therefore equivalent to hasOwn here:
                // stored values are never `undefined`.
                const distinct = headersDistinct[lower];
                if (distinct === undefined) {
                    headersDistinct[lower] = [rawVal];
                } else {
                    distinct.push(rawVal);
                }
                if (lower === "content-length" && headers[lower] !== undefined) {
                    duplicateContentLength = true;
                }
                if (lower === "set-cookie") {
                    const existingCookie = headers[lower];
                    if (existingCookie === undefined) headers[lower] = [rawVal];
                    else existingCookie.push(rawVal);
                } else {
                    const existingValue = headers[lower];
                    headers[lower] = existingValue === undefined ? rawVal : `${existingValue}, ${rawVal}`;
                }
            }
            return { headers, rawHeaders, headersDistinct, duplicateContentLength };
        }

        function applyTrailersToMessage(message, trailerLines) {
            if (!message || !trailerLines || trailerLines.length === 0) return;
            const parsed = parseRawHeaderLines(trailerLines);
            message.trailers = parsed.headers;
            message.rawTrailers = parsed.rawHeaders;
            message.trailersDistinct = parsed.headersDistinct;
        }

        function resolveFramingMode(parsed) {
            const headers = parsed.headers;
            // `headers` is always the null-prototype object built by
            // parseRawHeaderLines, so direct indexing matches hasOwn.
            const hasTe = headers["transfer-encoding"] !== undefined;
            const hasCl = headers["content-length"] !== undefined;
            if (hasTe && hasCl) {
                throw makeNodeError(
                    makeError,
                    "HPE_UNEXPECTED_CONTENT_LENGTH",
                    "Transfer-Encoding and Content-Length cannot both be present",
                );
            }
            if (hasTe) {
                const rawTe = stringCoerce(headers["transfer-encoding"]);
                const parts = httpSplit(rawTe, ",");
                const tokens = [];
                let chunkedCount = 0;
                for (let i = 0; i < parts.length; i++) {
                    const tok = stringToLowerCase(httpTrimOws(parts[i]));
                    if (!httpIsToken(tok)) {
                        throw makeNodeError(makeError, "HPE_INVALID_HEADER_TOKEN", "Invalid Transfer-Encoding");
                    }
                    if (tok === "chunked") {
                        chunkedCount += 1;
                    } else if (tok !== "gzip" && tok !== "deflate" && tok !== "compress" && tok !== "x-gzip") {
                        throw makeNodeError(makeError, "HPE_INVALID_CONSTANT", "Unsupported Transfer-Encoding");
                    }
                    tokens.push(tok);
                }
                if (tokens.length === 0 || chunkedCount !== 1 || tokens[tokens.length - 1] !== "chunked") {
                    throw makeNodeError(
                        makeError,
                        "HPE_INVALID_CONSTANT",
                        "Transfer-Encoding must end with a single chunked coding",
                    );
                }
                return { mode: "chunked", length: 0 };
            }
            if (hasCl) {
                if (parsed.duplicateContentLength) {
                    throw makeNodeError(
                        makeError,
                        "HPE_UNEXPECTED_CONTENT_LENGTH",
                        "Duplicate Content-Length header",
                    );
                }
                const clStr = httpTrimOws(stringCoerce(headers["content-length"]));
                if (!httpIsDigits(clStr)) {
                    throw makeNodeError(makeError, "HPE_INVALID_CONTENT_LENGTH", "Invalid Content-Length");
                }
                const len = httpNumberCoerce(clStr);
                if (!bootNumberIsSafeInteger(len) || len < 0) {
                    throw makeNodeError(makeError, "HPE_INVALID_CONTENT_LENGTH", "Invalid Content-Length");
                }
                return { mode: "length", length: len };
            }
            return { mode: "none", length: 0 };
        }

        function wantsUpgrade(headers) {
            if (headers.upgrade === undefined) return false;
            const upgradeValues = httpSplit(stringCoerce(headers.upgrade), ",");
            for (let v = 0; v < upgradeValues.length; v++) {
                const parts = httpSplit(httpTrimOws(upgradeValues[v]), "/");
                if (parts.length > 2) {
                    throw makeNodeError(makeError, "HPE_INVALID_HEADER_TOKEN", "Invalid Upgrade protocol");
                }
                for (let i = 0; i < parts.length; i++) {
                    if (!httpIsToken(parts[i])) {
                        throw makeNodeError(makeError, "HPE_INVALID_HEADER_TOKEN", "Invalid Upgrade protocol");
                    }
                }
            }
            if (headers.connection === undefined) return false;
            let upgrade = false;
            const connectionValues = httpSplit(stringCoerce(headers.connection), ",");
            for (let v = 0; v < connectionValues.length; v++) {
                const token = httpTrimOws(connectionValues[v]);
                if (!httpIsToken(token)) {
                    throw makeNodeError(makeError, "HPE_INVALID_HEADER_TOKEN", "Invalid Connection option");
                }
                if (stringToLowerCase(token) === "upgrade") upgrade = true;
            }
            return upgrade;
        }

        function createChunkedBodyDecoder(onChunk, onEnd, onError, maxTrailerBytes = HTTP_MAX_HEADER_SIZE) {
            // Same clamp as createHeaderAccumulator (L3): a NaN / non-positive
            // maxHeaderSize must fall back to the default cap, never disable it.
            const trailerCap = numberIsInteger(maxTrailerBytes) && maxTrailerBytes > 0
                ? mathMin(maxTrailerBytes, 1024 * 1024)
                : HTTP_MAX_HEADER_SIZE;
            let mode = "size"; // "size" | "data" | "data-cr" | "data-lf" | "trailer-start" | "trailer-line" | "done"
            let sizeLineBytes = [];
            let remaining = 0;
            let trailerBytes = 0;
            let trailerLineBytes = [];
            let sawCr = false;
            let completed = false;

            function fail(code, msg) {
                if (mode === "done") return new makeUint8Array(0);
                mode = "done";
                completed = false;
                onError(makeNodeError(makeError, code, msg));
                return new makeUint8Array(0);
            }

            return {
                get complete() {
                    return completed;
                },
                push(data) {
                    if (mode === "done" || data.length === 0) return new makeUint8Array(0);
                    let pos = 0;
                    while (pos < data.length && mode !== "done") {
                        if (mode === "size") {
                            const b = data[pos++];
                            if (b === 10 && !sawCr) {
                                return fail("HPE_INVALID_CHUNK_SIZE", "Bare LF in HTTP chunk size line");
                            }
                            if (sawCr && b !== 10) {
                                return fail("HPE_INVALID_CHUNK_SIZE", "Bare CR in HTTP chunk size line");
                            }
                            if (b === 10 && sawCr) {
                                sawCr = false;
                                // Strip trailing CR accumulated into sizeLineBytes.
                                if (sizeLineBytes.length > 0 && sizeLineBytes[sizeLineBytes.length - 1] === 13) {
                                    httpArrayPopIntrinsic(sizeLineBytes);
                                }
                                const chunkSize = httpParseChunkSizeLine(sizeLineBytes);
                                sizeLineBytes.length = 0;
                                if (chunkSize < 0 || chunkSize > HTTP_MAX_CHUNK_BYTES) {
                                    return fail("HPE_INVALID_CHUNK_SIZE", "Invalid HTTP chunk size");
                                }
                                if (chunkSize === 0) {
                                    mode = "trailer-start";
                                    trailerBytes = 0;
                                } else {
                                    remaining = chunkSize;
                                    mode = "data";
                                }
                            } else {
                                if (sizeLineBytes.length >= 64) {
                                    return fail("HPE_INVALID_CHUNK_SIZE", "Invalid chunk size line");
                                }
                                sawCr = b === 13;
                                sizeLineBytes.push(b);
                            }
                        } else if (mode === "data") {
                            const avail = data.length - pos;
                            const take = avail < remaining ? avail : remaining;
                            const slice = uint8ViewSlice(data, pos, pos + take);
                            pos += take;
                            remaining -= take;
                            if (remaining === 0) {
                                mode = "data-cr";
                            }
                            if (take > 0 && onChunk(toBuffer(slice)) === false) {
                                return uint8ViewSlice(data, pos);
                            }
                        } else if (mode === "data-cr") {
                            if (data[pos++] !== 13) {
                                return fail("HPE_INVALID_CHUNK_SIZE", "Missing CRLF after HTTP chunk");
                            }
                            mode = "data-lf";
                        } else if (mode === "data-lf") {
                            if (data[pos++] !== 10) {
                                return fail("HPE_INVALID_CHUNK_SIZE", "Missing CRLF after HTTP chunk");
                            }
                            mode = "size";
                            sawCr = false;
                        } else if (mode === "trailer-start") {
                            const b = data[pos++];
                            if (b !== 13) trailerLineBytes.push(b);
                            trailerBytes += 1;
                            if (trailerBytes > trailerCap) {
                                return fail("HPE_HEADER_OVERFLOW", "HTTP chunked trailers exceed maxHeaderSize");
                            }
                            if (b === 13) {
                                mode = "trailer-end-lf";
                            } else {
                                sawCr = false;
                                mode = "trailer-line";
                            }
                        } else if (mode === "trailer-end-lf") {
                            const b = data[pos++];
                            trailerBytes += 1;
                            if (trailerBytes > trailerCap) {
                                return fail("HPE_HEADER_OVERFLOW", "HTTP chunked trailers exceed maxHeaderSize");
                            }
                            if (b !== 10) {
                                return fail("HPE_INVALID_CHUNK_SIZE", "Invalid HTTP chunked trailer");
                            }
                            const leftover = uint8ViewSlice(data, pos);
                            let trailerLines = [];
                            if (trailerLineBytes.length > 2) {
                                const trailerBuf = new makeUint8Array(trailerLineBytes.length);
                                for (let ti = 0; ti < trailerLineBytes.length; ti++) trailerBuf[ti] = trailerLineBytes[ti];
                                const trailerText = latin1DecodeFast(trailerBuf, 0, trailerBuf.length);
                                const splitLines = httpSplit(trailerText, "\r\n");
                                for (let ti = 0; ti < splitLines.length; ti++) {
                                    if (splitLines[ti].length > 0) trailerLines.push(splitLines[ti]);
                                }
                            }
                            try {
                                if (trailerLines.length > 0) parseRawHeaderLines(trailerLines);
                            } catch (trailerErr) {
                                return fail(
                                    trailerErr && typeof trailerErr.code === "string" ? trailerErr.code : "HPE_INVALID_HEADER_TOKEN",
                                    "Invalid HTTP chunked trailer header",
                                );
                            }
                            mode = "done";
                            completed = true;
                            onEnd(leftover, trailerLines);
                            return leftover;
                        } else if (mode === "trailer-line") {
                            const b = data[pos++];
                            trailerLineBytes.push(b);
                            trailerBytes += 1;
                            if (trailerBytes > trailerCap) {
                                return fail("HPE_HEADER_OVERFLOW", "HTTP chunked trailers exceed maxHeaderSize");
                            }
                            if (b === 10 && sawCr) {
                                sawCr = false;
                                mode = "trailer-start";
                            } else {
                                sawCr = b === 13;
                            }
                        }
                    }
                    return new makeUint8Array(0);
                },
            };
        }

        const kRequestBodyRead = Symbol("requestBodyRead");
        const kResponseResume = Symbol("responseResume");
        const kResponseDestroy = Symbol("responseDestroy");

        class IncomingMessage extends Readable {
            constructor(socket) {
                super();
                this.socket = socket;
                this.httpVersion = "1.1";
                this.httpVersionMajor = 1;
                this.httpVersionMinor = 1;
                this.complete = false;
                this.aborted = false;
                this.headers = {};
                this.rawHeaders = [];
                this.headersDistinct = {};
                this.trailers = {};
                this.trailersDistinct = {};
                this.rawTrailers = [];
                this.method = null;
                this.url = "";
                this.statusCode = null;
                this.statusMessage = null;
            }

            _read() {
                this[kRequestBodyRead]?.();
                this[kResponseResume]?.();
            }

            _destroy(err, callback) {
                const hook = this[kResponseDestroy];
                this[kResponseDestroy] = undefined;
                if (typeof hook === "function") {
                    try {
                        hook(err);
                    } catch {
                        // Ignore cleanup errors while tearing down the response.
                    }
                }
                const socket = this.socket;
                if (!this.complete && socket && !httpTopWeakSetHas(httpUpgradedSockets, socket) && !socket.destroyed) {
                    try {
                        socket.destroy();
                    } catch {
                        // Ignore socket teardown errors.
                    }
                }
                callback(err);
            }

            setTimeout(msecs, cb) {
                if (this.socket && typeof this.socket.setTimeout === "function") {
                    this.socket.setTimeout(msecs, cb);
                }
                return this;
            }
        }

        // W4-3 direct delivery for IncomingMessage bodies: when the
        // message is flowing with data listeners and an empty buffer,
        // stream.js push() would emit synchronously anyway — this skips
        // its validation, buffer accounting, and per-chunk pull
        // microtask, emitting the (encoding-converted) chunk directly.
        // Every other state (paused, buffered, consume transform,
        // subclassed or instance-patched push) falls back to push()
        // with its exact backpressure semantics.
        // The stream readable-state symbol lives in the stream group's
        // internal exports (the same route node:http2 uses); resolve it
        // once here and simply never take the direct path when absent.
        const httpKReadableState = (() => {
            try {
                if (typeof deps !== "object" || deps === null || typeof deps._getInternal !== "function") return null;
                const streamInternal = deps._getInternal("stream");
                const sym = streamInternal ? streamInternal.kReadableState : null;
                return typeof sym === "symbol" ? sym : null;
            } catch {
                return null;
            }
        })();
        function httpTryDirectDeliver(msg, chunk) {
            if (typeof httpKReadableState !== "symbol") return false;
            const rs = msg[httpKReadableState];
            if (!rs || rs.destroyed || rs.objectMode || rs.consume !== null) return false;
            if (rs.flowing !== true || rs.bufferLength !== 0 || rs.buffer.length - rs.bufferHead !== 0) return false;
            if (getPrototypeOf(msg) !== IncomingMessage.prototype || hasOwn(msg, "push")) return false;
            if (msg.listenerCount("data") === 0) return false;
            rs.reading = false;
            rs.didRead = true;
            let item = chunk;
            if (rs.encoding !== null && item instanceof Buffer) item = item.toString(rs.encoding);
            msg.emit("data", item);
            return true;
        }

        // Closure-private validated-header snapshots, keyed by message
        // instance in a WeakMap guest code cannot reach, forge, or mutate
        // (unlike a publicly mutable property on the message).
        const validatedHeadersMap = new makeWeakMap();
        function httpValidatedHeadersFor(msg, create) {
            let map = weakMapGet(validatedHeadersMap, msg);
            if (map === undefined || map === null) {
                if (!create) return null;
                map = new makeMap();
                weakMapSet(validatedHeadersMap, msg, map);
            }
            return map;
        }

        // Closure-private: never exposed on any prototype, so guest code
        // cannot forge a validated snapshot for an unchecked header.
        function markHeaderValidated(msg, lower, name, value) {
            httpMapSet(httpValidatedHeadersFor(msg, true), lower, {
                name,
                value: arrayIsArray(value) ? httpArraySliceIntrinsic(value) : value,
            });
        }

        function clearValidatedHeader(msg, lower) {
            const validated = httpValidatedHeadersFor(msg, false);
            if (validated !== null) httpMapDelete(validated, lower);
        }

        class OutgoingMessage extends Writable {
            constructor() {
                super({ autoDestroy: false });
                this.socket = null;
                this.headersSent = false;
                this.sendDate = true;
                this.chunkedEncoding = false;
                this.useChunkedEncodingByDefault = false;
                this.shouldKeepAlive = true;
                this._headers = new makeMap();
                this._headerNames = new makeMap();
                // Validated-header snapshots live only in the closure-private
                // `validatedHeadersMap` above (lower-name -> {name, value}):
                // _appendHeadersToHead may skip re-validation ONLY when the
                // live name/value still exactly match the snapshot; any
                // direct `_headers` / `_headerNames` mutation falls back to
                // full validation.
                this._trailers = new makeMap();
                this._bodyWritten = false;
                // Set when `end(chunk)` is the very next write, so the head,
                // body, and (for chunked) final terminator coalesce into one
                // socket write. Only armed when nothing else is in flight.
                this._endChunkPending = false;
                this._chunkTerminatorWritten = false;
            }

            _destroy(err, callback) {
                const socket = this.socket;
                if (socket && !httpTopWeakSetHas(httpUpgradedSockets, socket) && !socket.destroyed) {
                    try {
                        socket.destroy();
                    } catch {
                        // Ignore socket teardown errors.
                    }
                }
                callback(err);
            }

            end(chunkOrCb, encodingOrCb, maybeCb) {
                const ws = this._writableState;
                const hasChunk = chunkOrCb !== undefined && chunkOrCb !== null && typeof chunkOrCb !== "function";
                if (
                    hasChunk && !ws.ended && !this.headersSent && ws.queue.length === 0 && !ws.writing &&
                    ws.corked === 0
                ) {
                    this._endChunkPending = true;
                }
                try {
                    return super.end(chunkOrCb, encodingOrCb, maybeCb);
                } catch (error) {
                    this._endChunkPending = false;
                    throw error;
                }
            }

            setHeader(name, value) {
                if (this.headersSent) {
                    throw makeNodeError(makeError, "ERR_HTTP_HEADERS_SENT", "Cannot set headers after they are sent to the client");
                }
                validateHeaderNameFn(name);
                const normalized = stringifyHeaderValueFn(name, value);
                const lower = stringToLowerCase(name);
                const stored = arrayIsArray(normalized) ? httpArraySliceIntrinsic(normalized) : normalized;
                httpMapSet(this._headers, lower, stored);
                httpMapSet(this._headerNames, lower, name);
                markHeaderValidated(this, lower, name, stored);
                return this;
            }

            appendHeader(name, value) {
                if (this.headersSent) {
                    throw makeNodeError(makeError, "ERR_HTTP_HEADERS_SENT", "Cannot append headers after they are sent to the client");
                }
                validateHeaderNameFn(name);
                const normalized = stringifyHeaderValueFn(name, value);
                const lower = stringToLowerCase(name);
                const existing = httpMapGet(this._headers, lower);
                const incoming = arrayIsArray(normalized) ? httpArraySliceIntrinsic(normalized) : [normalized];
                if (existing === undefined) {
                    httpMapSet(this._headers, lower, incoming.length === 1 ? incoming[0] : incoming);
                    httpMapSet(this._headerNames, lower, name);
                } else {
                    // Re-validate the pre-existing name/value before combining
                    // (and before marking the result validated): a direct
                    // `_headers`/`_headerNames` mutation carrying CRLF must
                    // throw ERR_INVALID_CHAR here, never be laundered into
                    // a validated snapshot by this append. Use the freshly
                    // stringified (primitive, validated) existing values.
                    const existingName = httpMapGet(this._headerNames, lower) || name;
                    validateHeaderNameFn(existingName);
                    const existingSafe = stringifyHeaderValueFn(existingName, existing);
                    const arr = arrayIsArray(existingSafe) ? httpArraySliceIntrinsic(existingSafe) : [existingSafe];
                    for (let i = 0; i < incoming.length; i++) arr.push(incoming[i]);
                    httpMapSet(this._headers, lower, arr);
                }
                markHeaderValidated(
                    this,
                    lower,
                    httpMapGet(this._headerNames, lower) || name,
                    httpMapGet(this._headers, lower),
                );
                return this;
            }

            addTrailers(headers) {
                if (!headers || typeof headers !== "object") {
                    throw makeNodeError(makeTypeError, "ERR_INVALID_ARG_TYPE", "headers must be an object or array");
                }
                const appendTrailer = (name, value) => {
                    validateHeaderNameFn(name);
                    const normalized = stringifyHeaderValueFn(name, value);
                    const lower = stringToLowerCase(name);
                    const incoming = arrayIsArray(normalized) ? normalized : [normalized];
                    let entry = httpMapGet(this._trailers, lower);
                    if (entry === undefined) {
                        entry = { name, values: [] };
                        httpMapSet(this._trailers, lower, entry);
                    } else {
                        entry.name = name;
                    }
                    for (let i = 0; i < incoming.length; i++) entry.values.push(incoming[i]);
                };
                if (arrayIsArray(headers)) {
                    if (headers.length > 0 && arrayIsArray(headers[0])) {
                        for (let i = 0; i < headers.length; i++) {
                            const pair = headers[i];
                            if (!arrayIsArray(pair) || pair.length !== 2) {
                                throw makeNodeError(makeTypeError, "ERR_INVALID_ARG_TYPE", "trailer entries must be [name, value] pairs");
                            }
                            appendTrailer(stringCoerce(pair[0]), pair[1]);
                        }
                    } else {
                        for (let i = 0; i + 1 < headers.length; i += 2) {
                            appendTrailer(stringCoerce(headers[i]), headers[i + 1]);
                        }
                    }
                } else {
                    const keys = objectKeys(headers);
                    for (let i = 0; i < keys.length; i++) {
                        appendTrailer(keys[i], headers[keys[i]]);
                    }
                }
            }

            _trailerTerminatorText() {
                if (httpMapSize(this._trailers) === 0) return "0\r\n\r\n";
                let text = "0\r\n";
                const trailerEntries = httpMapValueList(this._trailers);
                for (let t = 0; t < trailerEntries.length; t++) {
                    const entry = trailerEntries[t];
                    validateHeaderNameFn(entry.name);
                    for (let i = 0; i < entry.values.length; i++) {
                        const safe = stringifyHeaderScalarFn(entry.name, entry.values[i]);
                        text += `${entry.name}: ${safe}\r\n`;
                    }
                }
                return text + "\r\n";
            }

            getRawHeaderNames() {
                const entries = httpMapEntryList(this._headerNames);
                const out = [];
                for (let i = 0; i < entries.length; i++) out.push(entries[i][1]);
                return out;
            }

            setTimeout(msecs, callback) {
                if (typeof callback === "function") this.once("timeout", callback);
                if (this.socket && typeof this.socket.setTimeout === "function") {
                    this.socket.setTimeout(msecs, () => this.emit("timeout"));
                }
                return this;
            }

            getHeader(name) {
                const value = httpMapGet(this._headers, stringToLowerCase(stringCoerce(name)));
                return arrayIsArray(value) ? httpArraySliceIntrinsic(value) : value;
            }

            getHeaders() {
                const out = objectCreate(null);
                const entries = httpMapEntryList(this._headers);
                for (let i = 0; i < entries.length; i++) {
                    const k = entries[i][0];
                    const v = entries[i][1];
                    // Null-prototype target: plain assignment is safe.
                    out[k] = arrayIsArray(v) ? httpArraySliceIntrinsic(v) : v;
                }
                return out;
            }

            getHeaderNames() {
                const entries = httpMapEntryList(this._headers);
                const out = [];
                for (let i = 0; i < entries.length; i++) out.push(entries[i][0]);
                return out;
            }

            hasHeader(name) {
                return httpMapHas(this._headers, stringToLowerCase(stringCoerce(name)));
            }

            removeHeader(name) {
                if (this.headersSent) {
                    throw makeNodeError(makeError, "ERR_HTTP_HEADERS_SENT", "Cannot remove headers after they are sent");
                }
                const lower = stringToLowerCase(stringCoerce(name));
                httpMapDelete(this._headers, lower);
                httpMapDelete(this._headerNames, lower);
                clearValidatedHeader(this, lower);
            }

            _formatHeadersLines() {
                const lines = [];
                const iter = httpMapEntries(this._headers);
                for (;;) {
                    const step = httpMapIterNext !== null ? httpMapIterNext(iter) : iter.next();
                    if (step.done) break;
                    const lower = step.value[0];
                    const val = step.value[1];
                    const name = httpMapGet(this._headerNames, lower) || lower;
                    validateHeaderNameFn(name);
                    // Revalidate on serialization so mutable header state can
                    // never place a CRLF delimiter on the wire.
                    const safe = stringifyHeaderValueFn(name, val);
                    if (arrayIsArray(safe)) {
                        for (let i = 0; i < safe.length; i++) {
                            lines.push(`${name}: ${safe[i]}`);
                        }
                    } else {
                        lines.push(`${name}: ${safe}`);
                    }
                }
                return lines;
            }

            // Single-pass head serialization: iterate the header map once,
            // validating each name/value exactly as `_formatHeadersLines`
            // does, appending directly into the head string — no entry-list
            // or lines-array allocation. `head` must end with CRLF; each
            // header line is appended with its own trailing CRLF.
            _appendHeadersToHead(head) {
                const iter = httpMapEntries(this._headers);
                const validated = httpValidatedHeadersFor(this, false);
                for (;;) {
                    const step = httpMapIterNext !== null ? httpMapIterNext(iter) : iter.next();
                    if (step.done) break;
                    const lower = step.value[0];
                    const val = step.value[1];
                    const name = httpMapGet(this._headerNames, lower) || lower;
                    // Fast path: this exact name/value pair was already
                    // validated (and stringified exactly once) by
                    // setHeader/appendHeader/writeHead or an internal
                    // _computeHead insert, and the live map entries still
                    // match the snapshot element-for-element. Anything
                    // else (direct `_headers` mutation, non-string
                    // injection, forged names) falls through to the full
                    // re-validation below and fails closed as before.
                    let fastOk = false;
                    if (validated !== null) {
                        const rec = httpMapGet(validated, lower);
                        if (rec && rec.name === name) {
                            const snap = rec.value;
                            if (arrayIsArray(val)) {
                                if (arrayIsArray(snap) && snap.length === val.length) {
                                    let same = true;
                                    for (let i = 0; i < val.length; i++) {
                                        if (val[i] !== snap[i]) { same = false; break; }
                                    }
                                    if (same) {
                                        for (let i = 0; i < snap.length; i++) {
                                            head += `${name}: ${snap[i]}\r\n`;
                                        }
                                        fastOk = true;
                                    }
                                }
                            } else if (typeof val === "string" && val === snap) {
                                head += `${name}: ${snap}\r\n`;
                                fastOk = true;
                            }
                        }
                    }
                    if (fastOk) continue;
                    validateHeaderNameFn(name);
                    if (arrayIsArray(val)) {
                        for (let i = 0; i < val.length; i++) {
                            head += `${name}: ${stringifyHeaderScalarFn(name, val[i])}\r\n`;
                        }
                    } else {
                        head += `${name}: ${stringifyHeaderScalarFn(name, val)}\r\n`;
                    }
                }
                return head;
            }

            flushHeaders() {
                if (!this.headersSent) {
                    this._sendHead();
                }
            }

            _sendHead() {
                this.headersSent = true;
            }
        }

        class ServerResponse extends OutgoingMessage {
            constructor(req) {
                super();
                this.req = req;
                this.statusCode = 200;
                this.statusMessage = undefined;
                this.socket = req.socket;
                this._continueSent = false;
                this.strictContentLength = false;
                this._strictSent = 0;
                this._strictPendingLen = -1;
                this._strictPendingChunk = null;
                this._strictPendingEnc = null;
                this._swdCallback = null;
                this._swdHandler = (err) => {
                    const cb = this._swdCallback;
                    this._swdCallback = null;
                    if (typeof cb !== "function") return;
                    if (err && this.socket && (this.socket.destroyed
                        || err.code === "EPIPE" || err.code === "ECONNRESET"
                        || err.code === "ECONNABORTED" || err.code === "ERR_STREAM_DESTROYED")) {
                        cb();
                    } else {
                        cb(err);
                    }
                };
                this.useChunkedEncodingByDefault = true;
                this._hasBody = req.method !== "HEAD";
                // RFC 9112 Connection is a comma-separated token list:
                // "keep-alive, close" must close, in either position.
                if (req.httpVersionMinor === 0) {
                    // "close" wins over "keep-alive" in either order:
                    // "Connection: keep-alive, close" must close.
                    this.shouldKeepAlive = httpConnectionHasToken(req.headers.connection, "keep-alive")
                        && !httpConnectionHasToken(req.headers.connection, "close");
                } else {
                    this.shouldKeepAlive = !httpConnectionHasToken(req.headers.connection, "close");
                }
            }

            writeHead(statusCode, statusMessageOrHeaders, maybeHeaders) {
                if (this.headersSent) {
                    throw makeNodeError(makeError, "ERR_HTTP_HEADERS_SENT", "Cannot write headers after they are sent to the client");
                }
                const code = httpNumberCoerce(statusCode);
                if (!numberIsInteger(code) || code < 100 || code > 999) {
                    throw makeNodeError(makeRangeError, "ERR_HTTP_INVALID_STATUS_CODE", `Invalid status code: ${statusCode}`);
                }
                this.statusCode = code;
                let headers = maybeHeaders;
                if (typeof statusMessageOrHeaders === "string") {
                    validateHeaderValueFn("statusMessage", statusMessageOrHeaders);
                    this.statusMessage = statusMessageOrHeaders;
                } else if (statusMessageOrHeaders && typeof statusMessageOrHeaders === "object") {
                    headers = statusMessageOrHeaders;
                }
                if (headers && typeof headers === "object") {
                    if (arrayIsArray(headers)) {
                        for (let i = 0; i + 1 < headers.length; i += 2) {
                            this.setHeader(stringCoerce(headers[i]), headers[i + 1]);
                        }
                    } else {
                        const keys = objectKeys(headers);
                        for (let i = 0; i < keys.length; i++) {
                            this.setHeader(keys[i], headers[keys[i]]);
                        }
                    }
                }
                return this;
            }

            writeContinue(callback) {
                if (!this.headersSent && this.socket && !this.socket.destroyed && !this._continueSent) {
                    this._continueSent = true;
                    if (typeof callback === "function") {
                        this.socket.write("HTTP/1.1 100 Continue\r\n\r\n", callback);
                    } else {
                        this.socket.write("HTTP/1.1 100 Continue\r\n\r\n");
                    }
                } else if (typeof callback === "function") {
                    scheduleMicrotask(callback);
                }
            }

            writeProcessing() {
                if (!this.headersSent && this.socket && !this.socket.destroyed && this.socket.writable) {
                    this.socket.write(latin1HeadBytes("HTTP/1.1 102 Processing\r\n\r\n"));
                }
            }

            writeEarlyHints(hints, callback) {
                if (!this.headersSent && this.socket && !this.socket.destroyed && hints && typeof hints === "object") {
                    let msg = "HTTP/1.1 103 Early Hints\r\n";
                    const keys = objectKeys(hints);
                    for (let i = 0; i < keys.length; i++) {
                        const name = stringCoerce(keys[i]);
                        validateHeaderNameFn(name);
                        const value = stringifyHeaderValueFn(name, hints[keys[i]]);
                        if (arrayIsArray(value)) {
                            for (let j = 0; j < value.length; j++) {
                                msg += `${name}: ${value[j]}\r\n`;
                            }
                        } else {
                            msg += `${name}: ${value}\r\n`;
                        }
                    }
                    msg += "\r\n";
                    const hintsBytes = latin1HeadBytes(msg);
                    if (typeof callback === "function") this.socket.write(hintsBytes, callback);
                    else this.socket.write(hintsBytes);
                } else if (typeof callback === "function") {
                    scheduleMicrotask(callback);
                }
            }

            setTimeout(msecs, cb) {
                if (this.socket && typeof this.socket.setTimeout === "function") {
                    this.socket.setTimeout(msecs, cb);
                }
                return this;
            }

            _validateOutgoingStatus() {
                if (this.headersSent) return;
                const statusNum = httpNumberCoerce(this.statusCode);
                if (!numberIsInteger(statusNum) || statusNum < 100 || statusNum > 999) {
                    throw makeNodeError(
                        makeRangeError,
                        "ERR_HTTP_INVALID_STATUS_CODE",
                        `Invalid status code: ${this.statusCode}`,
                    );
                }
            }

            _checkStrictPreflight(chunk, encoding) {
                if (!this.strictContentLength || !this._hasBody) return;
                if (chunk === undefined || chunk === null || typeof chunk === "function") return;
                const declared = this.getHeader("content-length");
                if (declared === undefined) return;
                const expected = httpNumberCoerce(declared);
                if (!numberIsInteger(expected) || expected < 0) return;
                let length;
                try {
                    const encKey = typeof encoding === "string" ? encoding : "utf8";
                    // Type-checked byte length without re-encoding in
                    // _write (see _strictPendingLen consumption there).
                    // String chunks on the fast path use the exact ASCII/
                    // latin1 length; everything else goes through toBytes.
                    const fastLen = typeof chunk === "string" ? httpBodyFastLength(chunk, encKey) : -1;
                    if (fastLen >= 0) length = fastLen;
                    else length = toBytes(chunk, encKey).length;
                } catch {
                    return;
                }
                this._strictPendingLen = length;
                this._strictPendingChunk = chunk;
                this._strictPendingEnc = typeof encoding === "string" ? encoding : "utf8";
                const sent = this._strictSent + length;
                if (sent > expected) {
                    throw makeNodeError(
                        makeError,
                        "ERR_HTTP_CONTENT_LENGTH_MISMATCH",
                        `Response body's content-length of ${sent} byte(s) does not match the content-length of ${expected} byte(s) set in header`,
                    );
                }
            }

            write(chunk, encoding, callback) {
                this._validateOutgoingStatus();
                this._checkStrictPreflight(chunk, encoding);
                return super.write(chunk, encoding, callback);
            }

            end(chunk, encoding, callback) {
                this._validateOutgoingStatus();
                this._checkStrictPreflight(chunk, encoding);
                if (this._tryFastEnd(chunk, encoding, callback)) return this;
                return super.end(chunk, encoding, callback);
            }

            // W4-3 fast path for the overwhelmingly common
            // `writeHead(...); end(body)` / `end(body)` shape: one
            // coalesced socket write, then the exact finish sequence
            // stream.js would run for _final (finished flag, microtask
            // 'finish', finishEmitted, queued end callbacks, socket.end
            // when not keep-alive). Any doubt (chunked framing, trailers,
            // strict content-length, busy/destroyed stream or socket,
            // oversized or non-byte chunk) falls back to the ordinary
            // Writable path untouched — chunked/Transfer-Encoding is
            // guarded before _computeHead() can mutate headersSent, and
            // if _computeHead() still selects chunked the head is
            // written first so the fallback cannot drop it.
            _tryFastEnd(chunkOrCb, encodingOrCb, maybeCb) {
                if (this.strictContentLength || this.headersSent || this.destroyed) return false;
                if (getPrototypeOf(this) !== ServerResponse.prototype) return false;
                if (hasOwn(this, "_write") || hasOwn(this, "_final") || hasOwn(this, "_computeHead")) return false;
                const ws = this._writableState;
                if (!ws || ws.ended || ws.destroyed || ws.writing || ws.corked !== 0) return false;
                if (ws.queue.length - ws.queueHead !== 0) return false;
                const socket = this.socket;
                if (!socket || socket.destroyed || !socket.writable) return false;
                if (httpMapSize(this._trailers) !== 0) return false;
                let chunk = chunkOrCb;
                let enc = encodingOrCb;
                let cb = null;
                if (typeof chunkOrCb === "function") {
                    cb = chunkOrCb;
                    chunk = undefined;
                } else if (typeof encodingOrCb === "function") {
                    cb = encodingOrCb;
                    enc = undefined;
                } else if (typeof maybeCb === "function") {
                    cb = maybeCb;
                }
                // Never call _computeHead() (which sets headersSent)
                // before checking chunked encoding: if _computeHead
                // flips chunkedEncoding and we fell back, the slow path
                // would skip the head (headersSent) and lose it.
                if (this.chunkedEncoding || this.hasHeader("transfer-encoding")) return false;
                // No explicit encoding: Writable.end() would use
                // ws.defaultEncoding (setDefaultEncoding), not utf8.
                const effectiveEnc = enc || ws.defaultEncoding || "utf8";
                let bytes = null;
                let head;
                try {
                    if (chunk !== undefined && chunk !== null) {
                        if (typeof chunk !== "string" && !(chunk instanceof makeUint8Array)) return false;
                        bytes = httpToBytes(chunk, effectiveEnc);
                        if (bytes.length > 60000) return false;
                    }
                } catch {
                    return false;
                }
                try {
                    head = this._computeHead(bytes === null ? 0 : bytes.length);
                } catch (headErr) {
                    // Mirror _write failing inside Writable.end: the stream
                    // is destroyed with the validation error and the end
                    // callback is stranded in finishCallbacks, never called.
                    ws.ended = true;
                    ws.ending = true;
                    if (cb) {
                        if (!ws.finishCallbacks) ws.finishCallbacks = [];
                        ws.finishCallbacks.push(cb);
                    }
                    this.destroy(headErr);
                    return true;
                }
                if (this.chunkedEncoding) {
                    // _computeHead somehow still selected chunked (e.g. a
                    // header set from _onHeadersSent): headersSent is now
                    // true, so write the head before falling back or the
                    // slow path would drop it. It then frames the chunk.
                    if (socket && !socket.destroyed && socket.writable) {
                        try { socket.write(latin1HeadBytes(head)); } catch { /* slow path handles dead socket */ }
                    }
                    return false;
                }
                let combined;
                if (!this._hasBody || bytes === null || bytes.length === 0) {
                    combined = latin1HeadBytes(head);
                } else {
                    combined = coalesceLatin1Write(head, bytes, null);
                    if (combined === null) {
                        if (socket && !socket.destroyed && socket.writable) {
                            try { socket.write(latin1HeadBytes(head)); } catch { /* slow path handles dead socket */ }
                        }
                        return false;
                    }
                }
                ws.ended = true;
                ws.ending = true;
                ws.writing = true;
                const stream = this;
                const done = this._onSocketWriteDone((err) => {
                    ws.writing = false;
                    if (err) {
                        stream.destroy(err);
                        if (cb) {
                            try { cb(err); } catch (cbErr) { scheduleMicrotask(() => { throw cbErr; }); }
                        }
                        return;
                    }
                    if (ws.destroyed) {
                        if (cb) {
                            try { cb(makeNodeError(makeError, "ERR_STREAM_DESTROYED", "Socket was destroyed")); } catch (cbErr) { scheduleMicrotask(() => { throw cbErr; }); }
                        }
                        return;
                    }
                    if (!stream.shouldKeepAlive && socket && !socket.destroyed) socket.end();
                    ws.finished = true;
                    scheduleMicrotask(() => {
                        if (ws.destroyed && ws.errored) return;
                        // Node: end() callback fires before 'finish'.
                        try {
                            if (cb) cb();
                        } finally {
                            stream.emit("finish");
                            ws.finishEmitted = true;
                        }
                        while (ws.finishCallbacks && ws.finishCallbacks.length > 0) {
                            httpArrayShiftIntrinsic(ws.finishCallbacks)();
                        }
                        if (ws.autoDestroy && !ws.destroyed) stream.destroy();
                    });
                });
                try {
                    socket.write(combined, done);
                } catch (writeErr) {
                    ws.writing = false;
                    this._releaseSwd(done);
                    this.destroy(writeErr);
                    if (cb) {
                        try { cb(writeErr); } catch (cbErr) { scheduleMicrotask(() => { throw cbErr; }); }
                    }
                }
                return true;
            }

            _computeHead(bodyLenHint) {
                // Validate before marking headers sent (NHTTP-34): a caller
                // that catches ERR_HTTP_INVALID_STATUS_CODE must be able to
                // fix the status and retry instead of emitting a bodiless head.
                const statusNum = httpNumberCoerce(this.statusCode);
                if (!numberIsInteger(statusNum) || statusNum < 100 || statusNum > 999) {
                    throw makeNodeError(
                        makeRangeError,
                        "ERR_HTTP_INVALID_STATUS_CODE",
                        `Invalid status code: ${this.statusCode}`,
                    );
                }
                // `statusMessage` is a public mutable field: a custom
                // reason is re-validated on every serialization. The
                // default (undefined) reason comes from the frozen map
                // and reuses the pre-formatted cached status line.
                let statusLine = null;
                if (this.statusMessage === undefined) {
                    statusLine = httpStatusLineCache[statusNum] || null;
                    if (statusLine === null) {
                        const reason = stringCoerce(HTTP_STATUS_CODES[statusNum] ?? "OK");
                        validateHeaderValueFn("statusMessage", reason);
                        statusLine = `HTTP/1.1 ${statusNum} ${reason}\r\n`;
                        httpStatusLineCache[statusNum] = statusLine;
                    }
                } else {
                    const reason = stringCoerce(this.statusMessage ?? HTTP_STATUS_CODES[statusNum] ?? "OK");
                    validateHeaderValueFn("statusMessage", reason);
                    statusLine = `HTTP/1.1 ${statusNum} ${reason}\r\n`;
                }
                if (!this.headersSent) {
                    this.headersSent = true;
                    const onHeadersSent = this._onHeadersSent;
                    if (typeof onHeadersSent === "function") {
                        this._onHeadersSent = null;
                        onHeadersSent();
                    }
                }
                if (this.statusCode === 204 || this.statusCode === 304 || (this.statusCode >= 100 && this.statusCode < 200)) {
                    this._hasBody = false;
                }
                if (this.sendDate && !httpMapHas(this._headers, "date")) {
                    httpMapSet(this._headers, "date", httpDateString());
                    httpMapSet(this._headerNames, "date", "Date");
                    markHeaderValidated(this, "date", "Date", httpMapGet(this._headers, "date"));
                }
                if (!httpMapHas(this._headers, "connection")) {
                    httpMapSet(this._headers, "connection", this.shouldKeepAlive ? "keep-alive" : "close");
                    httpMapSet(this._headerNames, "connection", "Connection");
                    markHeaderValidated(this, "connection", "Connection", httpMapGet(this._headers, "connection"));
                } else if (httpConnectionHasToken(httpMapGet(this._headers, "connection"), "close")) {
                    this.shouldKeepAlive = false;
                }
                if (this._hasBody && !httpMapHas(this._headers, "content-length") && !httpMapHas(this._headers, "transfer-encoding")) {
                    if (bodyLenHint !== undefined) {
                        httpMapSet(this._headers, "content-length", stringCoerce(bodyLenHint));
                        httpMapSet(this._headerNames, "content-length", "Content-Length");
                        markHeaderValidated(this, "content-length", "Content-Length", httpMapGet(this._headers, "content-length"));
                        this.chunkedEncoding = false;
                    } else if (this.useChunkedEncodingByDefault) {
                        httpMapSet(this._headers, "transfer-encoding", "chunked");
                        httpMapSet(this._headerNames, "transfer-encoding", "Transfer-Encoding");
                        markHeaderValidated(this, "transfer-encoding", "Transfer-Encoding", "chunked");
                        this.chunkedEncoding = true;
                    }
                } else if (httpContains(stringToLowerCase(stringCoerce(httpMapGet(this._headers, "transfer-encoding") || "")), "chunked")) {
                    this.chunkedEncoding = true;
                }
                {
                    let head = this._appendHeadersToHead(statusLine);
                    return head + "\r\n";
                }
            }

            _sendHead(bodyLenHint) {
                if (this.headersSent) return;
                const head = this._computeHead(bodyLenHint);
                if (this.socket && !this.socket.destroyed) {
                    this.socket.write(latin1HeadBytes(head));
                }
            }

            _checkStrictLength(bytesLength) {
                const sent = this._strictSent + bytesLength;
                this._strictSent = sent;
                if (!this.strictContentLength || !this._hasBody) return;
                const declared = this.getHeader("content-length");
                if (declared === undefined) return;
                const expected = httpNumberCoerce(declared);
                if (!numberIsInteger(expected) || expected < 0) return;
                if (sent > expected) {
                    throw makeNodeError(
                        makeError,
                        "ERR_HTTP_CONTENT_LENGTH_MISMATCH",
                        `Response body's content-length of ${sent} byte(s) does not match the content-length of ${expected} byte(s) set in header`,
                    );
                }
            }

            _onSocketWriteDone(callback) {
                // A peer that disconnects mid-response must not surface as
                // an unhandled 'error' on the ServerResponse: the socket
                // layer has already torn the connection down (and the HTTP
                // parser aborted the request), so drop the failed write.
                // Reuse the per-instance bound handler when the slot is
                // free (Writable serializes _write calls, so it normally
                // is); fall back to a fresh closure if a prior write is
                // somehow still in flight.
                if (this._swdCallback === null) {
                    this._swdCallback = callback;
                    return this._swdHandler;
                }
                return (err) => {
                    if (err && this.socket && (this.socket.destroyed
                        || err.code === "EPIPE" || err.code === "ECONNRESET"
                        || err.code === "ECONNABORTED" || err.code === "ERR_STREAM_DESTROYED")) {
                        callback();
                    } else {
                        callback(err);
                    }
                };
            }

            _releaseSwd(socketCallback) {
                if (socketCallback === this._swdHandler) this._swdCallback = null;
            }

            _write(chunk, encoding, callback) {
                const bytes = httpToBytes(chunk, encoding || "utf8");
                const endChunk = this._endChunkPending;
                this._endChunkPending = false;
                if (this._hasBody && bytes.length > 0) {
                    // Consume the strict-length preflight computed by
                    // write()/end() for this exact chunk instead of
                    // re-deriving it (equal primitive strings have equal
                    // byte lengths, so the identity check is sound).
                    if (this._strictPendingLen >= 0
                        && this._strictPendingChunk === chunk
                        && this._strictPendingEnc === (encoding || "utf8")
                        && this._strictPendingLen === bytes.length) {
                        this._strictSent += bytes.length;
                        this._strictPendingLen = -1;
                        this._strictPendingChunk = null;
                        this._strictPendingEnc = null;
                    } else {
                        this._strictPendingLen = -1;
                        this._strictPendingChunk = null;
                        this._strictPendingEnc = null;
                        this._checkStrictLength(bytes.length);
                    }
                }
                const socketCallback = this._onSocketWriteDone(callback);
                if (!this.headersSent) {
                    const head = this._computeHead(endChunk ? bytes.length : undefined);
                    if (!this._hasBody || bytes.length === 0) {
                        if (this.socket && !this.socket.destroyed && this.socket.writable) {
                            if (endChunk && this._hasBody && this.chunkedEncoding) {
                                const combined = coalesceLatin1Write(head, null, this._trailerTerminatorText());
                                if (combined) {
                                    this.socket.write(combined, socketCallback);
                                    this._chunkTerminatorWritten = true;
                                } else {
                                    this.socket.write(latin1HeadBytes(head), socketCallback);
                                }
                            } else {
                                this.socket.write(latin1HeadBytes(head), socketCallback);
                            }
                            return;
                        }
                        this._releaseSwd(socketCallback);
                        callback();
                        return;
                    }
                    if (!this.socket || this.socket.destroyed || !this.socket.writable) {
                        this._releaseSwd(socketCallback);
                        if (this.socket && this.socket.destroyed) callback();
                        else callback(makeNodeError(makeError, "ERR_STREAM_DESTROYED", "Socket is destroyed"));
                        return;
                    }
                    if (this.chunkedEncoding) {
                        const prefix = `${httpToHexLower(bytes.length)}\r\n`;
                        const combined = coalesceLatin1Write(head + prefix, bytes, endChunk ? `\r\n${this._trailerTerminatorText()}` : "\r\n");
                        if (combined) {
                            this.socket.write(combined, socketCallback);
                            if (endChunk) this._chunkTerminatorWritten = true;
                        } else {
                            this.socket.write(latin1HeadBytes(head));
                            this.socket.write(prefix);
                            this.socket.write(bytes);
                            this.socket.write("\r\n", socketCallback);
                        }
                    } else {
                        const combined = coalesceLatin1Write(head, bytes, null);
                        if (combined) this.socket.write(combined, socketCallback);
                        else {
                            this.socket.write(latin1HeadBytes(head));
                            this.socket.write(bytes, socketCallback);
                        }
                    }
                    return;
                }
                if (!this._hasBody || bytes.length === 0) {
                    this._releaseSwd(socketCallback);
                    callback();
                    return;
                }
                if (!this.socket || this.socket.destroyed) {
                    this._releaseSwd(socketCallback);
                    if (this.socket && this.socket.destroyed) callback();
                    else callback(makeNodeError(makeError, "ERR_STREAM_DESTROYED", "Socket is destroyed"));
                    return;
                }
                if (this.chunkedEncoding) {
                    const prefix = `${httpToHexLower(bytes.length)}\r\n`;
                    this.socket.write(prefix);
                    this.socket.write(bytes);
                    this.socket.write("\r\n", socketCallback);
                } else {
                    this.socket.write(bytes, socketCallback);
                }
            }

            _final(callback) {
                if (this.strictContentLength && this._hasBody && this.hasHeader("content-length")) {
                    const expectedStrict = httpNumberCoerce(this.getHeader("content-length"));
                    if (numberIsInteger(expectedStrict) && expectedStrict >= 0 && this._strictSent !== expectedStrict) {
                        callback(makeNodeError(
                            makeError,
                            "ERR_HTTP_CONTENT_LENGTH_MISMATCH",
                            `Response body's content-length of ${this._strictSent} byte(s) does not match the content-length of ${expectedStrict} byte(s) set in header`,
                        ));
                        return;
                    }
                }
                const canWrite = this.socket && !this.socket.destroyed && this.socket.writable;
                if (!this.headersSent) {
                    const head = this._computeHead(0);
                    if (this._hasBody && this.chunkedEncoding && canWrite) {
                        const finishEnd = () => {
                            if (!this.shouldKeepAlive && this.socket && !this.socket.destroyed) {
                                this.socket.end();
                            }
                            callback();
                        };
                        const combined = coalesceLatin1Write(head, null, this._trailerTerminatorText());
                        if (combined) {
                            this.socket.write(combined, finishEnd);
                        } else {
                            this.socket.write(latin1HeadBytes(head));
                            this.socket.write(latin1HeadBytes(this._trailerTerminatorText()), finishEnd);
                        }
                        return;
                    }
                    if (canWrite) {
                        this.socket.write(latin1HeadBytes(head));
                    }
                    if (!this.shouldKeepAlive && this.socket && !this.socket.destroyed) {
                        this.socket.end();
                    }
                    callback();
                    return;
                }
                if (this._hasBody && this.chunkedEncoding && canWrite) {
                    if (this._chunkTerminatorWritten) {
                        this._chunkTerminatorWritten = false;
                        if (!this.shouldKeepAlive && this.socket && !this.socket.destroyed) {
                            this.socket.end();
                        }
                        callback();
                        return;
                    }
                    this.socket.write(latin1HeadBytes(this._trailerTerminatorText()), () => {
                        if (!this.shouldKeepAlive && this.socket && !this.socket.destroyed) {
                            this.socket.end();
                        }
                        callback();
                    });
                } else {
                    if (!this.shouldKeepAlive && this.socket && !this.socket.destroyed) {
                        this.socket.end();
                    }
                    callback();
                }
            }
        }

        // Single persistent listener slot per pooled client socket.
        // Exactly one set of data/end/error/close handlers is attached to
        // a net.Socket for its whole pooled lifetime (created by Agent)
        // and dispatches on `slot.mode`: "active" forwards to the current
        // ClientRequest handlers, "idle" forwards to the idle-eviction
        // callback, and any other mode ("transition"/"free") is a no-op.
        // This replaces 4 attach + 4 detach ops in Agent._releaseSocket
        // plus another 4-5 in ClientRequest._attachSocket on EVERY
        // keep-alive request with O(1) field writes. Ownership transfer
        // (client upgrade/CONNECT) explicitly detaches the persistent
        // set via httpSocketSlotDetachPersist so the socket surfaces
        // with zero HTTP listeners, exactly as before.
        const httpSocketSlots = new makeWeakMap();
        function httpSocketSlotFor(socket, agent) {
            if (!socket || (typeof socket !== "object" && typeof socket !== "function")) return null;
            let slot = weakMapGet(httpSocketSlots, socket);
            if (slot) {
                if (agent) slot.agent = agent;
                return slot;
            }
            slot = {
                agent: agent || null,
                mode: "free",
                req: null,
                idleEvict: null,
                idleName: null,
                attached: false,
                noDelaySet: false,
                timeoutArmed: false,
                timeoutValue: 0,
                header: null,
                onData: null,
                onEnd: null,
                onError: null,
                onClose: null,
            };
            slot.onData = (chunk) => {
                if (slot.mode === "active") {
                    const r = slot.req;
                    if (r) r.onData(chunk);
                } else if (slot.mode === "idle") {
                    const evict = slot.idleEvict;
                    if (evict) evict();
                }
            };
            slot.onEnd = () => {
                if (slot.mode === "active") {
                    const r = slot.req;
                    if (r) r.onEnd();
                } else if (slot.mode === "idle") {
                    const evict = slot.idleEvict;
                    if (evict) evict();
                }
            };
            slot.onError = (err) => {
                if (slot.mode === "active") {
                    const r = slot.req;
                    if (r) r.onError(err);
                } else if (slot.mode === "idle") {
                    const evict = slot.idleEvict;
                    if (evict) evict();
                }
            };
            slot.onClose = () => {
                if (slot.mode === "active") {
                    const r = slot.req;
                    if (r) r.onClose();
                } else if (slot.mode === "idle") {
                    const evict = slot.idleEvict;
                    if (evict) evict();
                }
            };
            weakMapSet(httpSocketSlots, socket, slot);
            if (typeof socket.on === "function") {
                try {
                    socket.on("data", slot.onData);
                    socket.on("end", slot.onEnd);
                    socket.on("error", slot.onError);
                    socket.on("close", slot.onClose);
                    slot.attached = true;
                } catch {
                    slot.attached = false;
                }
            }
            return slot;
        }
        function httpSocketSlotDetachPersist(socket) {
            if (!socket || (typeof socket !== "object" && typeof socket !== "function")) return;
            const slot = weakMapGet(httpSocketSlots, socket);
            if (!slot) return;
            if (slot.attached && typeof socket.removeListener === "function") {
                try {
                    socket.removeListener("data", slot.onData);
                    socket.removeListener("end", slot.onEnd);
                    socket.removeListener("error", slot.onError);
                    socket.removeListener("close", slot.onClose);
                } catch { /* ignore teardown errors */ }
            }
            slot.attached = false;
            slot.req = null;
            slot.idleEvict = null;
            slot.idleName = null;
            slot.mode = "detached";
            slot.header = null;
            httpWeakMapDelete(httpSocketSlots, socket);
        }
        // Always clear the socket timeout when resetting a pooled socket:
        // guest code may have armed one externally via socket.setTimeout()
        // outside our slot bookkeeping, and it must never leak across reuse.
        function httpSocketClearTimeout(socket, slot) {
            if (slot) {
                slot.timeoutArmed = false;
                slot.timeoutValue = 0;
            }
            // net.Socket arms its timer only while `timeout > 0`, so a
            // zero field proves nothing is armed (any externally armed
            // timeout sets the field nonzero and still gets cleared).
            if (socket && socket.timeout === 0) return;
            if (socket && typeof socket.setTimeout === "function") socket.setTimeout(0);
        }

        class Agent extends EventEmitter {
            constructor(options = {}) {
                super();
                const opts = options && typeof options === "object" ? options : {};
                this.keepAlive = Boolean(ownOpt(opts, "keepAlive"));
                this.keepAliveMsecs = httpNumberCoerce(ownOpt(opts, "keepAliveMsecs") ?? 1000);
                this.maxSockets = ownOpt(opts, "maxSockets") ?? Infinity;
                this.maxTotalSockets = ownOpt(opts, "maxTotalSockets") ?? Infinity;
                this.maxFreeSockets = ownOpt(opts, "maxFreeSockets") ?? 256;
                this.timeout = ownOpt(opts, "timeout");
                const schedulingOpt = ownOpt(opts, "scheduling");
                this.scheduling = schedulingOpt === "fifo" ? "fifo" : "lifo";
                this.defaultPort = 80;
                this.protocol = "http:";
                weakMapSet(httpAgentTransports, this, "http:");
                // Null-prototype maps: a polluted Object.prototype setter
                // can never intercept a pool-key write.
                this.freeSockets = objectCreate(null);
                this.sockets = objectCreate(null);
                this.requests = objectCreate(null);
                this._idleCleanups = new makeWeakMap();
                this._queues = objectCreate(null);
                this._everQueued = false;
                this._activeTracked = new httpWeakSetCtor();
                this._socketPoolable = new makeWeakMap();
            }

            getName(options = {}) {
                // Own properties only: a polluted Object.prototype can
                // never inject a host/port/socketPath into the pool key.
                const hostName = ownOpt(options, "host") || ownOpt(options, "hostname") || "localhost";
                const port = ownOpt(options, "port") || this.defaultPort;
                const localAddress = ownOpt(options, "localAddress") || "";
                const family = ownOpt(options, "family") || "";
                const socketPath = ownOpt(options, "socketPath") || "";
                let name = `${hostName}:${port}:${localAddress}`;
                if (family) name += `:${family}`;
                if (socketPath) name += `:${socketPath}`;
                return name;
            }

            createConnection(options, cb) {
                let connectOpts = options;
                if (options && typeof options === "object") {
                    connectOpts = httpCopyOwnIntoNull(objectCreate(null), options);
                    defineDataProp(connectOpts, "path", ownOpt(options, "socketPath"));
                }
                if (connectOpts && typeof connectOpts === "object") {
                    // The AbortSignal belongs to the ClientRequest, never to
                    // the underlying net.Socket stream options.
                    delete connectOpts.signal;
                }
                return netMod.connect(connectOpts, cb);
            }

            _detachIdleListeners(socket) {
                const cleanup = weakMapGet(this._idleCleanups, socket);
                if (cleanup) {
                    httpWeakMapDelete(this._idleCleanups, socket);
                    cleanup();
                }
            }

            _activeForName(name) {
                const list = this.sockets[name];
                return list ? list.length : 0;
            }

            _totalActiveSockets() {
                let total = 0;
                const keys = objectKeys(this.sockets);
                for (let i = 0; i < keys.length; i++) total += this.sockets[keys[i]].length;
                return total;
            }

            _removeActiveSocket(name, socket) {
                const list = this.sockets[name];
                if (!list) return;
                const idx = list.indexOf(socket);
                if (idx !== -1) list.splice(idx, 1);
                if (list.length === 0) delete this.sockets[name];
            }

            _trackActiveSocket(name, socket) {
                if (name === null || name === undefined || !socket) return;
                if (!this.sockets[name]) this.sockets[name] = [];
                if (!this.sockets[name].includes(socket)) this.sockets[name].push(socket);
                if (httpWeakSetHas(this._activeTracked, socket)) return;
                httpWeakSetAdd(this._activeTracked, socket);
                socket.once("close", () => {
                    this._removeActiveSocket(name, socket);
                    httpWeakSetDelete(this._activeTracked, socket);
                    this._processQueues();
                });
            }

            _prepareSocket(sock, reused) {
                if (!reused && this.keepAlive && typeof sock.setKeepAlive === "function") {
                    sock.setKeepAlive(true, this.keepAliveMsecs);
                }
                if (this.timeout !== undefined && typeof sock.setTimeout === "function") {
                    const slot = httpSocketSlotFor(sock, this);
                    const timeoutMs = httpNumberCoerce(this.timeout);
                    if (slot) {
                        // Reapplied on every reuse (NHTTP-36) but only when
                        // the armed value actually changed; a prior request
                        // timeout cleared it back to 0 on release.
                        if (slot.timeoutValue !== timeoutMs) {
                            sock.setTimeout(this.timeout);
                            slot.timeoutValue = timeoutMs;
                            slot.timeoutArmed = timeoutMs > 0;
                        }
                    } else {
                        sock.setTimeout(this.timeout);
                    }
                } else if (reused && typeof sock.setTimeout === "function") {
                    // No agent timeout to arm on reuse: always clear any
                    // externally set socket timeout so it cannot leak
                    // across pooled reuse. A zero `timeout` field proves
                    // none is armed (see httpSocketClearTimeout).
                    if (sock.timeout !== 0) sock.setTimeout(0);
                    const slot = weakMapGet(httpSocketSlots, sock);
                    if (slot) {
                        slot.timeoutArmed = false;
                        slot.timeoutValue = 0;
                    }
                }
            }

            _tryAcquireNow(name, connectFn, poolable) {
                if (poolable && this.keepAlive) {
                    const freeList = this.freeSockets[name];
                    if (arrayIsArray(freeList)) {
                        while (freeList.length > 0) {
                            // "fifo" reuses the OLDEST idle socket (front
                            // of the list); "lifo" reuses the newest (back).
                            const sock = this.scheduling === "fifo"
                                ? httpArrayShiftIntrinsic(freeList)
                                : httpArrayPopIntrinsic(freeList);
                            if (sock) {
                                this._detachIdleListeners(sock);
                                if (!sock.destroyed && sock.readable && sock.writable) {
                                    this._trackActiveSocket(name, sock);
                                    this._prepareSocket(sock, true);
                                    if (freeList.length === 0) delete this.freeSockets[name];
                                    return { socket: sock, reused: true, name };
                                }
                                if (!sock.destroyed) sock.destroy();
                            }
                        }
                        if (freeList.length === 0) delete this.freeSockets[name];
                    }
                }
                if (numberIsFinite(this.maxSockets) && this.maxSockets > 0
                    && this._activeForName(name) >= this.maxSockets) {
                    return null;
                }
                if (numberIsFinite(this.maxTotalSockets) && this.maxTotalSockets > 0
                    && this._totalActiveSockets() >= this.maxTotalSockets) {
                    return null;
                }
                const sock = connectFn();
                this._trackActiveSocket(name, sock);
                this._prepareSocket(sock, false);
                return { socket: sock, reused: false, name };
            }

            _processQueues() {
                // Fast exit for agents that have never queued a request
                // (the common keep-alive pool case): no queue can exist.
                if (!this._everQueued) return;
                let progressed = true;
                while (progressed) {
                    progressed = false;
                    const qnames = objectKeys(this._queues);
                    for (let qi = 0; qi < qnames.length; qi++) {
                        const qname = qnames[qi];
                        const queue = this._queues[qname];
                        if (!queue || queue.length === 0) continue;
                        // Node dequeues pending requests FIFO regardless of
                        // socket scheduling (scheduling only orders
                        // freeSockets reuse in _tryAcquireNow).
                        const entry = httpArrayShiftIntrinsic(queue);
                        let acquired = null;
                        try {
                            acquired = this._tryAcquireNow(entry.name, entry.connect, entry.poolable);
                        } catch (err) {
                            const reqList0 = this.requests[entry.name];
                            if (reqList0) {
                                const ri0 = reqList0.indexOf(entry.request);
                                if (ri0 !== -1) reqList0.splice(ri0, 1);
                                if (reqList0.length === 0) delete this.requests[entry.name];
                            }
                            if (queue.length === 0) delete this._queues[qname];
                            try { entry.request.destroy(err); } catch { /* ignore teardown errors */ }
                            progressed = true;
                            break;
                        }
                        if (!acquired) {
                            queue.splice(0, 0, entry);
                            continue;
                        }
                        const reqList = this.requests[entry.name];
                        if (reqList) {
                            const ri = reqList.indexOf(entry.request);
                            if (ri !== -1) reqList.splice(ri, 1);
                            if (reqList.length === 0) delete this.requests[entry.name];
                        }
                        if (queue.length === 0) delete this._queues[qname];
                        acquired.poolable = entry.poolable;
                        weakMapSet(this._socketPoolable, acquired.socket, entry.poolable);
                        progressed = true;
                        entry.onSocket(acquired);
                        break;
                    }
                }
            }

            _acquireSocket(options, name, connect, request, onSocketAcquired) {
                // The pooling flag and the concurrency-accounting bucket
                // are separate: name === null marks a non-poolable request
                // (never reuse/release into freeSockets), but its sockets
                // still count against the origin bucket from
                // getName(options) so maxSockets/maxTotalSockets apply to
                // keepAlive:false and unhashable-policy (e.g.
                // checkServerIdentity) requests alike (L1).
                const entryPoolable = name !== null;
                let resolvedName;
                if (name === null || name === undefined) resolvedName = this.getName(options);
                else resolvedName = name;
                const connectFn = typeof connect === "function" ? connect : () => this.createConnection(options);
                const acquired = this._tryAcquireNow(resolvedName, connectFn, entryPoolable);
                if (acquired) {
                    acquired.poolable = entryPoolable;
                    weakMapSet(this._socketPoolable, acquired.socket, acquired.poolable);
                    return acquired;
                }
                if (request && typeof onSocketAcquired === "function") {
                    const entry = {
                        request,
                        name: resolvedName,
                        poolable: entryPoolable,
                        connect: connectFn,
                        onSocket: onSocketAcquired,
                    };
                    if (!this._queues[resolvedName]) this._queues[resolvedName] = [];
                    this._everQueued = true;
                    this._queues[resolvedName].push(entry);
                    if (!this.requests[resolvedName]) this.requests[resolvedName] = [];
                    this.requests[resolvedName].push(request);
                    return { socket: null, reused: false, name: resolvedName, queued: true, poolable: entryPoolable };
                }
                const sock = connectFn();
                this._trackActiveSocket(resolvedName, sock);
                this._prepareSocket(sock, false);
                weakMapSet(this._socketPoolable, sock, entryPoolable);
                return { socket: sock, reused: false, name: resolvedName, poolable: entryPoolable };
            }

            _enforceMaxFreeTotal() {
                if (!numberIsFinite(this.maxTotalSockets) || this.maxTotalSockets <= 0) return;
                let totalFree = 0;
                const freeKeys0 = objectKeys(this.freeSockets);
                for (let i = 0; i < freeKeys0.length; i++) totalFree += this.freeSockets[freeKeys0[i]].length;
                while (totalFree > this.maxTotalSockets) {
                    let evicted = false;
                    const freeKeys = objectKeys(this.freeSockets);
                    for (let i = 0; i < freeKeys.length; i++) {
                        const list = this.freeSockets[freeKeys[i]];
                        if (!list || list.length === 0) continue;
                        const victim = httpArrayShiftIntrinsic(list);
                        if (list.length === 0) delete this.freeSockets[freeKeys[i]];
                        this._detachIdleListeners(victim);
                        if (!victim.destroyed) victim.destroy();
                        totalFree -= 1;
                        evicted = true;
                        break;
                    }
                    if (!evicted) break;
                }
            }

            _releaseSocket(name, socket) {
                this._removeActiveSocket(name, socket);
                const slot = socket ? httpSocketSlotFor(socket, this) : null;
                if (slot) {
                    // Always socket.setTimeout(0) on pooled reset, even if
                    // our bookkeeping armed nothing (external timeouts).
                    httpSocketClearTimeout(socket, slot);
                } else if (typeof socket?.setTimeout === "function") {
                    socket.setTimeout(0);
                }
                const poolable = name !== null && name !== undefined && weakMapGet(this._socketPoolable, socket) !== false;
                if (poolable && this.keepAlive && socket && !socket.destroyed && socket.readable && socket.writable) {
                    if (!this.freeSockets[name]) this.freeSockets[name] = [];
                    if (this.freeSockets[name].length < this.maxFreeSockets) {
                        const list = this.freeSockets[name];
                        let idleTimer = null;
                        let idleEntry = null;
                        const evict = () => {
                            // Persistent slot dispatch can re-enter via a
                            // second event queued in the same turn; only the
                            // first idle eviction may act.
                            if (slot && slot.mode !== "idle") return;
                            this._detachIdleListeners(socket);
                            const idx = list.indexOf(socket);
                            if (idx !== -1) list.splice(idx, 1);
                            if (list.length === 0) delete this.freeSockets[name];
                            if (!socket.destroyed) socket.destroy();
                            this._processQueues();
                        };
                        // O(1) idle arming: flip the persistent slot to
                        // "idle" instead of attaching 4 socket listeners.
                        if (slot) {
                            slot.mode = "idle";
                            slot.idleName = name;
                            slot.idleEvict = evict;
                            slot.req = null;
                        } else {
                            socket.on("data", evict);
                            socket.on("end", evict);
                            socket.on("error", evict);
                            socket.on("close", evict);
                        }
                        weakMapSet(this._idleCleanups, socket, () => {
                            if (slot) {
                                if (slot.idleEvict === evict) slot.idleEvict = null;
                                if (slot.mode === "idle") slot.mode = "transition";
                                slot.idleName = null;
                            } else {
                                socket.removeListener("data", evict);
                                socket.removeListener("end", evict);
                                socket.removeListener("error", evict);
                                socket.removeListener("close", evict);
                            }
                            if (idleTimer !== null && timersMod !== null) {
                                timersMod.clearTimeout(idleTimer);
                                idleTimer = null;
                            }
                            if (idleEntry !== null) {
                                const entry = idleEntry;
                                idleEntry = null;
                                entry.deadline = 0;
                                httpSweepUnregister(this, entry);
                            }
                        });
                        list.push(socket);
                        if (this.timeout !== undefined && this.timeout > 0 && timersMod !== null) {
                            const timeoutMs = httpNumberCoerce(this.timeout);
                            if (timeoutMs >= 1000) {
                                // Coarse per-agent sweep instead of a
                                // per-socket timer (see httpSweepRegister).
                                const entry = {
                                    deadline: httpMonotonicNowMs() + timeoutMs,
                                    check(now) {
                                        if (entry.deadline !== 0 && now >= entry.deadline) {
                                            entry.deadline = 0;
                                            evict();
                                        }
                                    },
                                };
                                idleEntry = entry;
                                if (!httpSweepRegister(this, entry, httpSweepIntervalFor(timeoutMs))) {
                                    idleEntry = null;
                                    idleTimer = timersMod.setTimeout(evict, this.timeout);
                                    if (idleTimer && typeof idleTimer.unref === "function") idleTimer.unref();
                                }
                            } else {
                                idleTimer = timersMod.setTimeout(evict, this.timeout);
                                if (idleTimer && typeof idleTimer.unref === "function") idleTimer.unref();
                            }
                        }
                        this._enforceMaxFreeTotal();
                        this._processQueues();
                        return true;
                    }
                }
                if (slot) {
                    slot.mode = "free";
                    slot.req = null;
                    slot.idleEvict = null;
                    slot.idleName = null;
                }
                if (socket && !socket.destroyed) {
                    socket.end();
                }
                this._processQueues();
                return false;
            }

            destroy() {
                httpSweepStop(this);
                this._everQueued = false;
                const queues = this._queues;
                this._queues = objectCreate(null);
                this.requests = objectCreate(null);
                const qnames = objectKeys(queues);
                for (let qi = 0; qi < qnames.length; qi++) {
                    const queue = queues[qnames[qi]];
                    for (let i = 0; i < queue.length; i++) {
                        try { queue[i].request.destroy(); } catch { /* ignore teardown errors */ }
                    }
                }
                const destroyMap = (map) => {
                    const keys = objectKeys(map);
                    for (let i = 0; i < keys.length; i++) {
                        const list = map[keys[i]];
                        for (let j = 0; j < list.length; j++) {
                            list[j].destroy();
                        }
                        delete map[keys[i]];
                    }
                };
                destroyMap(this.freeSockets);
                destroyMap(this.sockets);
            }
        }

        const globalHttpAgent = new Agent({ keepAlive: true });

        // Fast path for simple absolute http(s) URL strings, avoiding
        // `new URL()` (measured 3.7-9.6 us vs Node's 0.16 us) on every
        // request. Returns { protocol, hostname, port, path } exactly as
        // the `new URL` branch below would derive them, or null to fall
        // back to `new URL` unchanged. The fast path is deliberately
        // conservative: ANYTHING non-ASCII/control/space/backslash,
        // credentials ('@'), IPv6 brackets, a '%' in the authority,
        // multi-colon authorities, out-of-range ports, dot-segment or
        // %2e paths, or path characters WHATWG URL would percent-encode
        // (`" < > \` ^ { } |`) falls back. Hosts are restricted to
        // [A-Za-z0-9.-] and lowercased exactly as URL does; fragments
        // are stripped and a missing path becomes "/" (+query).
        function parseSimpleHttpUrl(text) {
            if (typeof text !== "string" || text.length === 0) return null;
            for (let i = 0; i < text.length; i++) {
                const code = bootStringCharCodeAt(text, i);
                if (code < 33 || code > 126 || code === 92) return null;
            }
            const schemeEnd = stringIndexOf(text, "://");
            if (schemeEnd !== 4 && schemeEnd !== 5) return null;
            const scheme = stringToLowerCase(stringSlice(text, 0, schemeEnd));
            if (scheme !== "http" && scheme !== "https") return null;
            const authorityStart = schemeEnd + 3;
            if (authorityStart >= text.length) return null;
            let authorityEnd = text.length;
            for (let i = authorityStart; i < text.length; i++) {
                const code = bootStringCharCodeAt(text, i);
                if (code === 47 || code === 63 || code === 35) { authorityEnd = i; break; }
            }
            const authority = stringSlice(text, authorityStart, authorityEnd);
            if (authority.length === 0) return null;
            if (stringIndexOf(authority, "@") !== -1) return null;
            if (stringIndexOf(authority, "[") !== -1 || stringIndexOf(authority, "]") !== -1) return null;
            if (stringIndexOf(authority, "%") !== -1) return null;
            let hostPart = authority;
            let portValue = undefined;
            const colon = stringIndexOf(authority, ":");
            if (colon !== -1) {
                if (stringIndexOf(authority, ":", colon + 1) !== -1) return null;
                hostPart = stringSlice(authority, 0, colon);
                const portPart = stringSlice(authority, colon + 1);
                if (portPart.length > 0) {
                    if (!httpIsDigits(portPart)) return null;
                    if (portPart.length > 5) return null;
                    portValue = httpNumberCoerce(portPart);
                    if (portValue > 65535) return null;
                }
            }
            if (hostPart.length === 0) return null;
            for (let i = 0; i < hostPart.length; i++) {
                const code = bootStringCharCodeAt(hostPart, i);
                const alnum = (code >= 48 && code <= 57) || (code >= 65 && code <= 90) || (code >= 97 && code <= 122);
                if (!alnum && code !== 46 && code !== 45) return null;
            }
            // WHATWG numeric-host gate: a hostname's final label must start
            // with an ASCII letter. Otherwise the host is numeric-looking
            // and only an exact 4-octet dotted IPv4 (each octet 0..255, no
            // leading zeros) may stay on the fast path; anything else
            // (127.1, 999.999, 256.1.1.1, 01.2.3.4, trailing dot) falls
            // back to `new URL()` for exact WHATWG IPv4 parsing.
            {
                let finalStart = 0;
                for (let i = 0; i < hostPart.length; i++) {
                    if (bootStringCharCodeAt(hostPart, i) === 46) finalStart = i + 1;
                }
                if (finalStart >= hostPart.length) return null;
                const finalFirst = bootStringCharCodeAt(hostPart, finalStart);
                const finalIsLetter = (finalFirst >= 65 && finalFirst <= 90) || (finalFirst >= 97 && finalFirst <= 122);
                if (!finalIsLetter) {
                    let octetCount = 0;
                    let labelStart = 0;
                    let isIpv4 = true;
                    for (let i = 0; i <= hostPart.length; i++) {
                        if (i !== hostPart.length && bootStringCharCodeAt(hostPart, i) !== 46) continue;
                        const len = i - labelStart;
                        if (len === 0 || len > 3) isIpv4 = false;
                        else {
                            if (len > 1 && bootStringCharCodeAt(hostPart, labelStart) === 48) isIpv4 = false;
                            let val = 0;
                            for (let j = labelStart; j < i; j++) {
                                const c = bootStringCharCodeAt(hostPart, j);
                                if (c < 48 || c > 57) { isIpv4 = false; break; }
                                val = val * 10 + (c - 48);
                            }
                            if (val > 255) isIpv4 = false;
                        }
                        octetCount++;
                        labelStart = i + 1;
                    }
                    if (!isIpv4 || octetCount !== 4) return null;
                }
            }
            // WHATWG URL drops default ports (url.port === '' for http:80 /
            // https:443); mirror that with `undefined` here, which the
            // caller then resolves to the same numeric default port.
            if ((scheme === "http" && portValue === 80) || (scheme === "https" && portValue === 443)) {
                portValue = undefined;
            }
            let rawPath = "/";
            if (authorityEnd < text.length) {
                const term = bootStringCharCodeAt(text, authorityEnd);
                if (term === 47) rawPath = stringSlice(text, authorityEnd);
                else if (term === 63) rawPath = "/" + stringSlice(text, authorityEnd);
            }
            const hashIdx = stringIndexOf(rawPath, "#");
            if (hashIdx !== -1) rawPath = stringSlice(rawPath, 0, hashIdx);
            if (rawPath.length === 0) rawPath = "/";
            // Any query falls back to `new URL()`: WHATWG query
            // percent-encoding (e.g. a bare `'` or a trailing bare `?`)
            // must match exactly, which the raw fast path cannot guarantee.
            if (stringIndexOf(rawPath, "?") !== -1) return null;
            const qIdx = stringIndexOf(rawPath, "?");
            const pathOnly = qIdx === -1 ? rawPath : stringSlice(rawPath, 0, qIdx);
            if (stringIndexOf(pathOnly, "/./") !== -1 || stringIndexOf(pathOnly, "/../") !== -1) return null;
            if (pathOnly.length >= 2 && stringSlice(pathOnly, pathOnly.length - 2) === "/.") return null;
            if (pathOnly.length >= 3 && stringSlice(pathOnly, pathOnly.length - 3) === "/..") return null;
            for (let i = 0; i < pathOnly.length; i++) {
                const code = bootStringCharCodeAt(pathOnly, i);
                if (code === 34 || code === 60 || code === 62 || code === 96
                    || code === 94 || code === 123 || code === 124 || code === 125) return null;
                if (code === 37 && i + 2 < pathOnly.length
                    && bootStringCharCodeAt(pathOnly, i + 1) === 50
                    && (bootStringCharCodeAt(pathOnly, i + 2) === 101 || bootStringCharCodeAt(pathOnly, i + 2) === 69)) return null;
            }
            return {
                protocol: scheme + ":",
                hostname: stringToLowerCase(hostPart),
                port: portValue,
                path: rawPath,
            };
        }

        function parseHttpRequestArgs(urlOrOpts, optsOrCb, maybeCb, defaultProtocol, defaultPort, defaultAgent) {
            let options = objectCreate(null);
            let cb = null;
            if (typeof urlOrOpts === "string" || urlOrOpts instanceof URL) {
                const fastUrl = typeof urlOrOpts === "string" ? parseSimpleHttpUrl(urlOrOpts) : null;
                if (fastUrl !== null) {
                    options.protocol = fastUrl.protocol;
                    options.hostname = fastUrl.hostname;
                    options.port = fastUrl.port;
                    options.path = fastUrl.path;
                } else {
                    const u = urlOrOpts instanceof URL ? urlOrOpts : new URL(urlOrOpts);
                    options.protocol = u.protocol;
                    options.hostname = httpStripBrackets(u.hostname);
                    options.port = u.port ? httpNumberCoerce(u.port) : undefined;
                    options.path = u.pathname + u.search;
                    if (u.username || u.password) {
                        options.auth = `${bootDecodeURIComponent(u.username)}:${bootDecodeURIComponent(u.password)}`;
                    }
                }
                if (optsOrCb && typeof optsOrCb === "object") {
                    httpCopyOwnIntoNull(options, optsOrCb);
                    if (typeof maybeCb === "function") cb = maybeCb;
                } else if (typeof optsOrCb === "function") {
                    cb = optsOrCb;
                }
            } else if (urlOrOpts && typeof urlOrOpts === "object") {
                httpCopyOwnIntoNull(options, urlOrOpts);
                if (typeof optsOrCb === "function") cb = optsOrCb;
            } else {
                throw makeNodeError(makeTypeError, "ERR_INVALID_ARG_TYPE", "url or options must be provided");
            }

            let protocol = options.protocol || defaultProtocol;
            protocol = stringToLowerCase(stringCoerce(protocol));
            if (protocol !== defaultProtocol) {
                throw makeNodeError(
                    makeTypeError,
                    "ERR_INVALID_PROTOCOL",
                    `Protocol "${protocol}" not supported. Expected "${defaultProtocol}"`,
                );
            }
            options.protocol = protocol;
            options.port = httpNumberCoerce(options.port || (options.protocol === "https:" ? 443 : defaultPort));
            options.host = httpStripBrackets(options.hostname || options.host || "localhost");
            options.hostname = options.host;
            {
                const rawMethod = stringCoerce(options.method || "GET");
                let upper = "";
                for (let i = 0; i < rawMethod.length; i++) {
                    const code = bootStringCharCodeAt(rawMethod, i);
                    upper += stringFromCharCode(code >= 97 && code <= 122 ? code - 32 : code);
                }
                options.method = upper;
            }
            options.path = options.path || "/";
            if (options.agent === undefined) {
                options.agent = defaultAgent;
            }
            return { options, cb };
        }

        class ClientRequest extends OutgoingMessage {
            constructor(urlOrOpts, optsOrCb, maybeCb, defaults) {
                super();
                const cfg = defaults || { protocol: "http:", port: 80, agent: globalHttpAgent };
                const { options, cb } = parseHttpRequestArgs(
                    urlOrOpts,
                    optsOrCb,
                    maybeCb,
                    cfg.protocol,
                    cfg.port,
                    cfg.agent,
                );
                validateHeaderNameFn(options.method, "Method");
                if (httpPathInvalid(options.path)) {
                    throw makeNodeError(makeTypeError, "ERR_INVALID_CHAR", "Invalid character in request path");
                }

                this.method = options.method;
                this.path = options.path;
                this.host = options.host;
                this.port = options.port;
                this.protocol = options.protocol;
                this.aborted = false;
                this.reusedSocket = false;
                this.maxHeadersCount = options.maxHeadersCount ?? null;
                this._options = options;
                this._responseEmitted = false;
                this._pendingSocketWrites = [];
                this._pendingFinalCallback = null;
                this._queued = false;
                this._socketReleased = false;

                if (options.headers && typeof options.headers === "object") {
                    const keys = objectKeys(options.headers);
                    for (let i = 0; i < keys.length; i++) {
                        this.setHeader(keys[i], options.headers[keys[i]]);
                    }
                }
                if (options.auth && !httpMapHas(this._headers, "authorization")) {
                    const b64 = host.bufferEncode(host.bufferDecode(options.auth, "utf8"), "base64");
                    this.setHeader("Authorization", `Basic ${b64}`);
                }
                if (options.setHost !== false && !httpMapHas(this._headers, "host")) {
                    this.setHeader("Host", httpFormatHostHeader(this.host, this.port, this.protocol));
                }
                if (cb) {
                    this.once("response", bindAsyncContinuation(cb));
                }

                const AgentCtor = cfg.agentCtor || Agent;
                const agent = options.agent === false ? new AgentCtor({ keepAlive: false }) : (options.agent || cfg.agent);
                const agentBrand = agent && typeof agent === "object"
                    ? weakMapGet(httpAgentTransports, agent)
                    : undefined;
                if (agentBrand !== undefined) {
                    if (agentBrand !== options.protocol) {
                        throw makeNodeError(
                            makeTypeError,
                            "ERR_INVALID_PROTOCOL",
                            `Protocol "${options.protocol}" not supported by agent with protocol "${agentBrand}"`,
                        );
                    }
                } else if (agent && typeof agent.protocol === "string"
                    && stringToLowerCase(agent.protocol) !== options.protocol) {
                    throw makeNodeError(
                        makeTypeError,
                        "ERR_INVALID_PROTOCOL",
                        `Protocol "${options.protocol}" not supported by agent with protocol "${agent.protocol}"`,
                    );
                }
                if (cfg.agentCtor && agent !== false && options.agent !== undefined) {
                    // A TLS request must never be handed an HTTP agent's plain TCP transport,
                    // even if its mutable public `protocol` label was rewritten.
                    if (!(agent instanceof cfg.agentCtor) && agentBrand !== options.protocol) {
                        throw makeNodeError(
                            makeTypeError,
                            "ERR_INVALID_PROTOCOL",
                            `Protocol "${options.protocol}" requires an HTTPS agent`,
                        );
                    }
                }
                this._agent = agent;
                const acquired = agent._acquireSocket(
                    options,
                    undefined,
                    undefined,
                    this,
                    (acct) => this._onSocketAcquired(acct),
                );
                if (acquired.queued) {
                    this._queued = true;
                    this.socket = null;
                    this._agentKey = acquired.name;
                } else {
                    const acquiredSocket = acquired.socket;
                    const wantTls = options.protocol === "https:";
                    const isTlsSocket = Boolean(acquiredSocket) && isGenuineTlsSocket(acquiredSocket);
                    if (wantTls !== isTlsSocket) {
                        try {
                            if (acquiredSocket && typeof acquiredSocket.destroy === "function") {
                                if (agent && typeof agent._releaseSocket === "function") agent._removeActiveSocket?.(acquired.name, acquiredSocket);
                                acquiredSocket.destroy();
                            }
                        } catch {
                            // Ignore teardown errors for a rejected transport.
                        }
                        throw makeNodeError(
                            makeTypeError,
                            "ERR_INVALID_PROTOCOL",
                            wantTls
                                ? `Protocol "${options.protocol}" requires a TLS socket`
                                : `Protocol "${options.protocol}" requires a non-TLS socket`,
                        );
                    }
                    this.socket = acquiredSocket;
                    this.reusedSocket = acquired.reused;
                    this._agentKey = acquired.name;
                    if (options.timeout !== undefined) {
                        this.setTimeout(options.timeout);
                    }
                    this._attachSocket(this.socket);
                    const socketToEmit = this.socket;
                    scheduleNextTick(() => {
                        if (!this.destroyed) this.emit("socket", socketToEmit);
                    }, []);
                }
                if (options.signal && typeof options.signal.addEventListener === "function") {
                    const onAbort = () => {
                        if (this.destroyed) return;
                        this.aborted = true;
                        this.emit("abort");
                        const reason = options.signal.reason;
                        this.destroy(reason && typeof reason === "object"
                            ? reason
                            : makeNodeError(makeError, "AbortError", "The operation was aborted"));
                    };
                    // Retained so finish/close/destroy teardown can remove
                    // the listener from a long-lived signal (L2).
                    this._abortSignal = options.signal;
                    this._onAbort = onAbort;
                    if (options.signal.aborted) {
                        scheduleNextTick(onAbort, []);
                    } else {
                        options.signal.addEventListener("abort", onAbort, { once: true });
                    }
                }
            }

            _onSocketAcquired(acquired) {
                this._queued = false;
                const acquiredSocket = acquired ? acquired.socket : null;
                if (this.destroyed) {
                    // Destroyed while queued: release the socket/slot back
                    // to the agent without sending any ghost bytes (M3).
                    try {
                        if (acquiredSocket && this._agent && acquired.poolable
                            && typeof this._agent._releaseSocket === "function") {
                            this._agent._releaseSocket(acquired.name, acquiredSocket);
                        } else if (acquiredSocket && typeof acquiredSocket.destroy === "function") {
                            acquiredSocket.destroy();
                        }
                    } catch {
                        // Ignore teardown errors for a released socket.
                    }
                    this._pendingSocketWrites = [];
                    this._pendingFinalCallback = null;
                    return;
                }
                const wantTls = this.protocol === "https:";
                const isTlsSocket = Boolean(acquiredSocket) && isGenuineTlsSocket(acquiredSocket);
                if (wantTls !== isTlsSocket) {
                    try {
                        if (acquiredSocket && typeof acquiredSocket.destroy === "function") {
                            acquiredSocket.destroy();
                        }
                    } catch {
                        // Ignore teardown errors for a rejected transport.
                    }
                    this.destroy(makeNodeError(
                        makeTypeError,
                        "ERR_INVALID_PROTOCOL",
                        wantTls
                            ? `Protocol "${this.protocol}" requires a TLS socket`
                            : `Protocol "${this.protocol}" requires a non-TLS socket`,
                    ));
                    return;
                }
                this.socket = acquiredSocket;
                this.reusedSocket = acquired.reused;
                this._agentKey = acquired.name;
                if (this._deferredTimeout !== undefined) {
                    this.setTimeout(this._deferredTimeout);
                } else if (this._options.timeout !== undefined) {
                    this.setTimeout(this._options.timeout);
                }
                this._attachSocket(this.socket);
                if (!this.destroyed) {
                    const socketToEmit = this.socket;
                    scheduleNextTick(() => {
                        if (!this.destroyed) this.emit("socket", socketToEmit);
                    }, []);
                }
                const pendingWrites = this._pendingSocketWrites;
                this._pendingSocketWrites = [];
                for (let i = 0; i < pendingWrites.length; i++) {
                    const pending = pendingWrites[i];
                    this._endChunkPending = pending.endChunk;
                    this._writeNow(pending.chunk, pending.encoding, pending.callback);
                }
                if (this._pendingFinalCallback !== null) {
                    const finalCallback = this._pendingFinalCallback;
                    this._pendingFinalCallback = null;
                    this._final(finalCallback);
                }
            }

            _attachSocket(socket) {
                // Persistent slot: setNoDelay is applied once per socket
                // lifetime (not per keep-alive request), and the header
                // accumulator (with its scratch buffer) is reused across
                // requests on this connection when the cap matches.
                const slot = socket ? httpSocketSlotFor(socket, this._agent) : null;
                if (slot && !slot.noDelaySet && typeof socket.setNoDelay === "function") {
                    socket.setNoDelay(true);
                    slot.noDelaySet = true;
                } else if (!slot && socket && typeof socket.setNoDelay === "function") {
                    socket.setNoDelay(true);
                }
                let slotHandlers = null;
                const detachSocketSlot = () => {
                    if (slot && slotHandlers !== null && slot.req === slotHandlers) {
                        slot.req = null;
                        if (slot.mode === "active") slot.mode = "transition";
                    } else if (slotHandlers === null && socket && typeof socket.removeListener === "function") {
                        // Direct-attach fallback path (no persistent slot).
                        try {
                            socket.removeListener("data", onData);
                            socket.removeListener("end", onEnd);
                            socket.removeListener("error", onError);
                            socket.removeListener("close", onSocketClose);
                        } catch { /* ignore teardown errors */ }
                    }
                };
                const desiredHeaderCap = numberIsInteger(this._options.maxHeaderSize) && this._options.maxHeaderSize > 0
                    ? mathMin(this._options.maxHeaderSize, 1024 * 1024)
                    : HTTP_MAX_HEADER_SIZE;
                let header;
                if (slot && slot.header && slot.header.maxHeaderSize === desiredHeaderCap) {
                    header = slot.header;
                    header.reset();
                } else {
                    header = createHeaderAccumulator({ maxHeaderSize: this._options.maxHeaderSize });
                    if (slot) slot.header = header;
                }
                let headersParsed = false;
                let incoming = null;
                let mode = "eof";
                let remaining = 0;
                let chunkDecoder = null;
                let finished = false;
                let pendingChunked = null;
                let socketPausedForResponse = false;
                let informationalCount = 0;

                const clearReqTimeout = () => {
                    if (this._socketTimeoutHandler && typeof socket.removeListener === "function") {
                        socket.removeListener("timeout", this._socketTimeoutHandler);
                        this._socketTimeoutHandler = null;
                    }
                    if (this._agentTimeoutHandler && typeof socket.removeListener === "function") {
                        socket.removeListener("timeout", this._agentTimeoutHandler);
                        this._agentTimeoutHandler = null;
                    }
                    // Always socket.setTimeout(0) when resetting for reuse:
                    // an externally armed timeout must be cleared even when
                    // no handler/bookkeeping flag was set.
                    if (slot) {
                        httpSocketClearTimeout(socket, slot);
                    } else if (typeof socket.setTimeout === "function" && socket.timeout !== 0) {
                        socket.setTimeout(0);
                    }
                };

                // An agent-level timeout armed on the socket surfaces as a
                // request 'timeout' event (without destroying the request),
                // matching Node's Agent timeout forwarding.
                if (this._agent && this._agent.timeout !== undefined && this._agent.timeout > 0
                    && this._options.timeout === undefined) {
                    this._agentTimeoutHandler = () => {
                        if (!finished && !this.destroyed) this.emit("timeout");
                    };
                    socket.on("timeout", this._agentTimeoutHandler);
                }

                const pushResponse = (chunk) => {
                    if (!incoming || incoming.destroyed) return false;
                    if (httpTryDirectDeliver(incoming, chunk)) return true;
                    const more = incoming.push(chunk);
                    if (!more && !socket.destroyed) {
                        if (typeof socket.pause === "function") socket.pause();
                        socketPausedForResponse = true;
                    }
                    return more;
                };

                const feedChunked = (bytes) => {
                    if (!chunkDecoder || !bytes || bytes.length === 0) return;
                    const leftover = chunkDecoder.push(bytes);
                    if (leftover && leftover.length > 0) {
                        pendingChunked = toBuffer(leftover);
                        if (!socket.destroyed && typeof socket.pause === "function") socket.pause();
                        socketPausedForResponse = true;
                    }
                };

                const resumeResponse = () => {
                    if (finished || incoming === null || incoming.destroyed) return;
                    if (pendingChunked !== null) {
                        const next = pendingChunked;
                        pendingChunked = null;
                        feedChunked(next);
                        if (pendingChunked !== null) return;
                    }
                    if (socketPausedForResponse) {
                        socketPausedForResponse = false;
                        if (!socket.destroyed && typeof socket.resume === "function") socket.resume();
                    }
                };

                const finishResponse = (hasTrailing = false) => {
                    if (finished) return;
                    finished = true;
                    detachSocketSlot();
                    clearReqTimeout();
                    const resumePausedSocket = socketPausedForResponse;
                    pendingChunked = null;
                    socketPausedForResponse = false;
                    if (incoming) {
                        incoming.complete = true;
                        incoming[kResponseResume] = undefined;
                        incoming[kResponseDestroy] = undefined;
                        incoming.push(null);
                    }
                    // A slow consumer may have paused the socket at the high
                    // water mark. Resume before releasing it to a keep-alive
                    // pool so the next response can flow.
                    if (resumePausedSocket && !socket.destroyed && typeof socket.resume === "function") {
                        socket.resume();
                    }
                    const respConnection = incoming ? incoming.headers.connection : "";
                    this._socketReleased = true;
                    let pooled = false;
                    if (!hasTrailing && this._agent && this._agent.keepAlive
                        && !httpConnectionHasToken(respConnection, "close")) {
                        pooled = this._agent._releaseSocket(this._agentKey, socket);
                    }
                    if (!pooled && !socket.destroyed) {
                        // Non-pooled finish: drop the active-socket slot at
                        // once and close gracefully with a bounded timer
                        // (the response is complete) so an unresponsive
                        // peer cannot pin the FD or the maxSockets slot
                        // behind a half-closed socket (L2).
                        if (this._agent && typeof this._agent._removeActiveSocket === "function") {
                            this._agent._removeActiveSocket(this._agentKey, socket);
                        }
                        socket.end();
                        if (timersMod !== null) {
                            const forceTimer = timersMod.setTimeout(() => {
                                if (!socket.destroyed) socket.destroy();
                            }, 250);
                            if (forceTimer && typeof forceTimer.unref === "function") forceTimer.unref();
                        }
                    }
                    // The request lifecycle is over once its response has
                    // been fully delivered; emitting 'close' through
                    // destroy() is safe now that the socket is released.
                    scheduleMicrotask(() => {
                        if (!this.destroyed) this.destroy();
                    });
                };

                let responseFailed = false;
                const failResponse = (err) => {
                    if (responseFailed) return;
                    responseFailed = true;
                    if (!incoming || incoming.destroyed) return;
                    const reason = err || makeNodeError(makeError, "ECONNRESET", "aborted");
                    incoming.aborted = true;
                    incoming.complete = false;
                    incoming[kResponseResume] = undefined;
                    try {
                        incoming.emit("aborted");
                    } catch {
                        // Aborted listeners cannot alter the teardown below.
                    }
                    if (!incoming.destroyed) incoming.destroy(reason);
                };

                const onError = (err) => {
                    const wasFinished = finished;
                    if (!wasFinished && headersParsed && incoming) {
                        failResponse(err);
                    }
                    if (!wasFinished) {
                        finished = true;
                        detachSocketSlot();
                        clearReqTimeout();
                        pendingChunked = null;
                        socketPausedForResponse = false;
                    }
                    if (!this.destroyed) {
                        this.destroy(err);
                    }
                };

                const abortResponse = () => {
                    if (finished) return;
                    onError(makeNodeError(makeError, "ECONNRESET", "aborted"));
                };

                const onSocketClose = () => {
                    if (finished) return;
                    abortResponse();
                };

                const onEnd = () => {
                    if (!headersParsed) {
                        onError(makeNodeError(makeError, "ECONNRESET", "socket hang up"));
                        return;
                    }
                    if (mode === "length" && remaining > 0) {
                        abortResponse();
                        return;
                    }
                    if (mode === "chunked" && chunkDecoder && !chunkDecoder.complete) {
                        abortResponse();
                        return;
                    }
                    finishResponse();
                };

                const onData = (chunk) => {
                    let bytes = chunk instanceof makeUint8Array ? chunk : toBytes(chunk, "utf8");
                    if (!headersParsed) {
                        for (;;) {
                            header.push(bytes);
                            if (isHeaderOverflow(header)) {
                                onError(makeNodeError(makeError, "HPE_HEADER_OVERFLOW", "HTTP response headers exceed maxHeaderSize"));
                                socket.destroy();
                                return;
                            }
                            if (header.end < 0) return;
                            const joined = header.join();
                            const termEnd = header.end;
                            header.reset();
                            const headText = latin1DecodeFast(joined, 0, termEnd - 3);
                            const lines = httpSplit(headText, "\r\n");
                            const statusLine = lines.length > 0 ? lines[0] : "";
                            const parsedStatus = httpParseStatusLine(statusLine);
                            if (!parsedStatus) {
                                onError(makeNodeError(makeError, "HPE_INVALID_STATUS", "Invalid HTTP response status line"));
                                socket.destroy();
                                return;
                            }
                            let parsedHeaders;
                            let framing;
                            const statusCode = parsedStatus.statusCode;
                            try {
                                parsedHeaders = parseRawHeaderLines(lines, 1);
                                if (this.maxHeadersCount !== null && this.maxHeadersCount !== undefined
                                    && lines.length - 1 > this.maxHeadersCount) {
                                    throw makeNodeError(makeError, "ERR_HTTP_MAX_HEADERS_COUNT_EXCEEDED", "Response headers exceed maxHeadersCount");
                                }
                                framing = statusCode >= 100 && statusCode < 200
                                    ? { mode: "none", length: 0 }
                                    : resolveFramingMode(parsedHeaders);
                            } catch (e) {
                                onError(e);
                                socket.destroy();
                                return;
                            }
                            const bodyFirst = uint8ViewSlice(joined, termEnd + 1);
                            if (statusCode === 101) {
                                const upgradeIncoming = new IncomingMessage(socket);
                                upgradeIncoming.httpVersion = `${parsedStatus.major}.${parsedStatus.minor}`;
                                upgradeIncoming.httpVersionMajor = httpNumberCoerce(parsedStatus.major);
                                upgradeIncoming.httpVersionMinor = httpNumberCoerce(parsedStatus.minor);
                                upgradeIncoming.statusCode = statusCode;
                                upgradeIncoming.statusMessage = parsedStatus.reason;
                                upgradeIncoming.headers = parsedHeaders.headers;
                                upgradeIncoming.rawHeaders = parsedHeaders.rawHeaders;
                                upgradeIncoming.headersDistinct = parsedHeaders.headersDistinct;
                                upgradeIncoming.complete = true;
                                headersParsed = true;
                                finished = true;
                                detachSocketSlot();
                                httpSocketSlotDetachPersist(socket);
                                clearReqTimeout();
                                pendingChunked = null;
                                socketPausedForResponse = false;
                                incoming = upgradeIncoming;
                                this._socketReleased = true;
                                if (this.listenerCount("upgrade") > 0) {
                                    this._responseEmitted = true;
                                    this.emit("upgrade", upgradeIncoming, socket, toBuffer(bodyFirst));
                                    return;
                                }
                                // No upgrade owner: never fall through to ordinary
                                // framing or return a switched socket to keep-alive.
                                socket.destroy();
                                if (!this.destroyed) this.destroy();
                                return;
                            }
                            if (statusCode >= 100 && statusCode < 200) {
                                informationalCount += 1;
                                if (informationalCount > 16) {
                                    onError(makeNodeError(makeError, "HPE_HEADER_OVERFLOW", "Too many informational responses"));
                                    socket.destroy();
                                    return;
                                }
                                const info = new IncomingMessage(socket);
                                info.httpVersion = `${parsedStatus.major}.${parsedStatus.minor}`;
                                info.httpVersionMajor = httpNumberCoerce(parsedStatus.major);
                                info.httpVersionMinor = httpNumberCoerce(parsedStatus.minor);
                                info.statusCode = statusCode;
                                info.statusMessage = parsedStatus.reason;
                                info.headers = parsedHeaders.headers;
                                info.rawHeaders = parsedHeaders.rawHeaders;
                                info.headersDistinct = parsedHeaders.headersDistinct;
                                info.complete = true;
                                if (statusCode === 100) this.emit("continue");
                                if (finished || this.destroyed || socket.destroyed) return;
                                this.emit("information", info);
                                if (finished || this.destroyed || socket.destroyed) return;
                                if (bodyFirst.length === 0) return;
                                bytes = bodyFirst;
                                continue;
                            }
                            if (this.method === "CONNECT" && statusCode >= 200 && statusCode < 300) {
                                const connectIncoming = new IncomingMessage(socket);
                                connectIncoming.httpVersion = `${parsedStatus.major}.${parsedStatus.minor}`;
                                connectIncoming.httpVersionMajor = httpNumberCoerce(parsedStatus.major);
                                connectIncoming.httpVersionMinor = httpNumberCoerce(parsedStatus.minor);
                                connectIncoming.statusCode = statusCode;
                                connectIncoming.statusMessage = parsedStatus.reason;
                                connectIncoming.headers = parsedHeaders.headers;
                                connectIncoming.rawHeaders = parsedHeaders.rawHeaders;
                                connectIncoming.headersDistinct = parsedHeaders.headersDistinct;
                                connectIncoming.complete = true;
                                headersParsed = true;
                                finished = true;
                                detachSocketSlot();
                                httpSocketSlotDetachPersist(socket);
                                clearReqTimeout();
                                pendingChunked = null;
                                socketPausedForResponse = false;
                                incoming = connectIncoming;
                                this._socketReleased = true;
                                if (this.listenerCount("connect") > 0) {
                                    this._responseEmitted = true;
                                    this.emit("connect", connectIncoming, socket, toBuffer(bodyFirst));
                                    return;
                                }
                                socket.destroy();
                                if (!this.destroyed) this.destroy();
                                return;
                            }
                            headersParsed = true;
                            incoming = new IncomingMessage(socket);
                            incoming.httpVersion = `${parsedStatus.major}.${parsedStatus.minor}`;
                            incoming.httpVersionMajor = httpNumberCoerce(parsedStatus.major);
                            incoming.httpVersionMinor = httpNumberCoerce(parsedStatus.minor);
                            incoming.statusCode = statusCode;
                            incoming.statusMessage = parsedStatus.reason;
                            incoming.headers = parsedHeaders.headers;
                            incoming.rawHeaders = parsedHeaders.rawHeaders;
                            incoming.headersDistinct = parsedHeaders.headersDistinct;
                            incoming[kResponseResume] = resumeResponse;
                            incoming[kResponseDestroy] = () => {
                                if (finished) return;
                                finished = true;
                                detachSocketSlot();
                                clearReqTimeout();
                                pendingChunked = null;
                                socketPausedForResponse = false;
                            };

                            this._responseEmitted = true;
                            this.emit("response", incoming);
                            if (incoming.destroyed || finished) return;

                            if (this.method === "HEAD" || incoming.statusCode === 204 || incoming.statusCode === 304) {
                                finishResponse(bodyFirst.length > 0);
                                return;
                            }
                            if (framing.mode === "chunked") {
                                mode = "chunked";
                                chunkDecoder = createChunkedBodyDecoder(
                                    (c) => pushResponse(c),
                                    (leftover, trailerLines) => {
                                        try { applyTrailersToMessage(incoming, trailerLines); } catch { /* validated by decoder */ }
                                        finishResponse(Boolean(leftover && leftover.length > 0));
                                    },
                                    (err) => onError(err),
                                    this._options.maxHeaderSize,
                                );
                                if (bodyFirst.length > 0) feedChunked(bodyFirst);
                            } else if (framing.mode === "length") {
                                mode = "length";
                                remaining = framing.length;
                                if (remaining === 0) {
                                    finishResponse(bodyFirst.length > 0);
                                } else if (bodyFirst.length > 0) {
                                    const take = uint8ViewSlice(bodyFirst, 0, mathMin(remaining, bodyFirst.length));
                                    remaining -= take.length;
                                    if (take.length > 0) pushResponse(toBuffer(take));
                                    if (remaining === 0) finishResponse(bodyFirst.length > take.length);
                                }
                            } else {
                                mode = "eof";
                                if (bodyFirst.length > 0) {
                                    pushResponse(toBuffer(bodyFirst));
                                }
                            }
                            return;
                        }
                    }

                    if (mode === "chunked") {
                        feedChunked(bytes);
                    } else if (mode === "length") {
                        const take = uint8ViewSlice(bytes, 0, mathMin(remaining, bytes.length));
                        remaining -= take.length;
                        if (take.length > 0) pushResponse(toBuffer(take));
                        if (remaining === 0) finishResponse(bytes.length > take.length);
                    } else {
                        if (bytes.length > 0) pushResponse(toBuffer(bytes));
                    }
                };

                if (slot && slot.attached) {
                    slotHandlers = { onData, onEnd, onError, onClose: onSocketClose };
                    slot.req = slotHandlers;
                    slot.mode = "active";
                    if (this._agent) slot.agent = this._agent;
                } else {
                    socket.on("data", onData);
                    socket.on("end", onEnd);
                    socket.on("error", onError);
                    socket.on("close", onSocketClose);
                }
            }

            _computeHead(bodyLenHint) {
                // Re-validate at serialization time (M1): a caller that
                // mutated req.method / req.path after construction must
                // fail closed before any header byte is framed.
                validateHeaderNameFn(this.method, "Method");
                if (httpPathInvalid(this.path)) {
                    throw makeNodeError(makeTypeError, "ERR_INVALID_CHAR", "Invalid character in request path");
                }
                if (!httpMapHas(this._headers, "connection")) {
                    const keep = this._agent && this._agent.keepAlive && this._agentKey !== null;
                    httpMapSet(this._headers, "connection", keep ? "keep-alive" : "close");
                    httpMapSet(this._headerNames, "connection", "Connection");
                    markHeaderValidated(this, "connection", "Connection", httpMapGet(this._headers, "connection"));
                }
                if (this.method !== "GET" && this.method !== "HEAD"
                    && !httpMapHas(this._headers, "content-length") && !httpMapHas(this._headers, "transfer-encoding")) {
                    if (bodyLenHint !== undefined) {
                        if (bodyLenHint > 0 || this.method === "POST" || this.method === "PUT" || this.method === "PATCH") {
                            httpMapSet(this._headers, "content-length", stringCoerce(bodyLenHint));
                            httpMapSet(this._headerNames, "content-length", "Content-Length");
                            markHeaderValidated(this, "content-length", "Content-Length", httpMapGet(this._headers, "content-length"));
                        }
                    } else {
                        httpMapSet(this._headers, "transfer-encoding", "chunked");
                        httpMapSet(this._headerNames, "transfer-encoding", "Transfer-Encoding");
                        markHeaderValidated(this, "transfer-encoding", "Transfer-Encoding", "chunked");
                        this.chunkedEncoding = true;
                    }
                } else if (httpContains(stringToLowerCase(stringCoerce(httpMapGet(this._headers, "transfer-encoding") || "")), "chunked")) {
                    this.chunkedEncoding = true;
                }
                let head = `${this.method} ${this.path} HTTP/1.1\r\n`;
                head = this._appendHeadersToHead(head);
                head += "\r\n";
                this.headersSent = true;
                return head;
            }

            _sendHead(bodyLenHint) {
                if (this.headersSent || !this.socket) return;
                const head = this._computeHead(bodyLenHint);
                if (this.socket && !this.socket.destroyed) {
                    this.socket.write(latin1HeadBytes(head));
                }
            }

            end(chunkOrCb, encodingOrCb, maybeCb) {
                if (this._tryFastEnd(chunkOrCb, encodingOrCb, maybeCb)) return this;
                return super.end(chunkOrCb, encodingOrCb, maybeCb);
            }

            // W4-3 fast path mirroring ServerResponse._tryFastEnd: one
            // coalesced socket write for the common `req.end()` /
            // `req.end(body)` on an acquired socket, then the exact
            // finish sequence. Queued (socketless) requests, chunked
            // framing, trailers, and busy/destroyed states fall back to
            // the ordinary Writable path untouched.
            _tryFastEnd(chunkOrCb, encodingOrCb, maybeCb) {
                if (this.headersSent || this.destroyed) return false;
                if (getPrototypeOf(this) !== ClientRequest.prototype) return false;
                if (hasOwn(this, "_write") || hasOwn(this, "_final") || hasOwn(this, "_computeHead")) return false;
                const ws = this._writableState;
                if (!ws || ws.ended || ws.destroyed || ws.writing || ws.corked !== 0) return false;
                if (ws.queue.length - ws.queueHead !== 0) return false;
                const socket = this.socket;
                if (!socket || socket.destroyed || !socket.writable) return false;
                if (httpMapSize(this._trailers) !== 0) return false;
                let chunk = chunkOrCb;
                let enc = encodingOrCb;
                let cb = null;
                if (typeof chunkOrCb === "function") {
                    cb = chunkOrCb;
                    chunk = undefined;
                } else if (typeof encodingOrCb === "function") {
                    cb = encodingOrCb;
                    enc = undefined;
                } else if (typeof maybeCb === "function") {
                    cb = maybeCb;
                }
                // Never call _computeHead() (which sets headersSent)
                // before checking chunked encoding: if _computeHead
                // flips chunkedEncoding and we fell back, the slow path
                // would skip the head (headersSent) and lose it.
                if (this.chunkedEncoding || this.hasHeader("transfer-encoding")) return false;
                // No explicit encoding: Writable.end() would use
                // ws.defaultEncoding (setDefaultEncoding), not utf8.
                const effectiveEnc = enc || ws.defaultEncoding || "utf8";
                let bytes = null;
                try {
                    if (chunk !== undefined && chunk !== null) {
                        if (typeof chunk !== "string" && !(chunk instanceof makeUint8Array)) return false;
                        bytes = httpToBytes(chunk, effectiveEnc);
                        if (bytes.length > 60000) return false;
                    }
                } catch {
                    return false;
                }
                let head;
                try {
                    head = this._computeHead(bytes === null ? 0 : bytes.length);
                } catch (headErr) {
                    ws.ended = true;
                    ws.ending = true;
                    if (cb) {
                        if (!ws.finishCallbacks) ws.finishCallbacks = [];
                        ws.finishCallbacks.push(cb);
                    }
                    this.destroy(headErr);
                    return true;
                }
                if (this.chunkedEncoding) {
                    // _computeHead somehow still selected chunked:
                    // headersSent is now true, so write the head before
                    // falling back or the slow path would drop it. It
                    // then frames the chunk.
                    if (socket && !socket.destroyed && socket.writable) {
                        try { socket.write(latin1HeadBytes(head)); } catch { /* slow path handles dead socket */ }
                    }
                    return false;
                }
                let combined;
                if (bytes === null || bytes.length === 0) {
                    combined = latin1HeadBytes(head);
                } else {
                    combined = coalesceLatin1Write(head, bytes, null);
                    if (combined === null) {
                        if (socket && !socket.destroyed && socket.writable) {
                            try { socket.write(latin1HeadBytes(head)); } catch { /* slow path handles dead socket */ }
                        }
                        return false;
                    }
                }
                ws.ended = true;
                ws.ending = true;
                ws.writing = true;
                const stream = this;
                const done = (err) => {
                    ws.writing = false;
                    if (err) {
                        stream.destroy(err);
                        if (cb) {
                            try { cb(err); } catch (cbErr) { scheduleMicrotask(() => { throw cbErr; }); }
                        }
                        return;
                    }
                    if (ws.destroyed) {
                        if (cb) {
                            try { cb(makeNodeError(makeError, "ERR_STREAM_DESTROYED", "Socket was destroyed")); } catch (cbErr) { scheduleMicrotask(() => { throw cbErr; }); }
                        }
                        return;
                    }
                    ws.finished = true;
                    scheduleMicrotask(() => {
                        if (ws.destroyed && ws.errored) return;
                        // Node: end() callback fires before 'finish'.
                        try {
                            if (cb) cb();
                        } finally {
                            stream.emit("finish");
                            ws.finishEmitted = true;
                        }
                        while (ws.finishCallbacks && ws.finishCallbacks.length > 0) {
                            httpArrayShiftIntrinsic(ws.finishCallbacks)();
                        }
                        if (ws.autoDestroy && !ws.destroyed) stream.destroy();
                    });
                };
                try {
                    socket.write(combined, done);
                } catch (writeErr) {
                    ws.writing = false;
                    this.destroy(writeErr);
                    if (cb) {
                        try { cb(writeErr); } catch (cbErr) { scheduleMicrotask(() => { throw cbErr; }); }
                    }
                }
                return true;
            }

            _write(chunk, encoding, callback) {
                if (!this.socket) {
                    this._pendingSocketWrites.push({
                        chunk,
                        encoding,
                        callback,
                        endChunk: this._endChunkPending,
                    });
                    this._endChunkPending = false;
                    return;
                }
                this._writeNow(chunk, encoding, callback);
            }

            _writeNow(chunk, encoding, callback) {
                const bytes = httpToBytes(chunk, encoding || "utf8");
                const endChunk = this._endChunkPending;
                this._endChunkPending = false;
                if (!this.headersSent) {
                    const head = this._computeHead(endChunk ? bytes.length : undefined);
                    if (!this.socket || this.socket.destroyed || !this.socket.writable) {
                        callback(makeNodeError(makeError, "ERR_STREAM_DESTROYED", "Socket destroyed"));
                        return;
                    }
                    if (bytes.length === 0) {
                        if (endChunk && this.chunkedEncoding) {
                            const combined = coalesceLatin1Write(head, null, this._trailerTerminatorText());
                            if (combined) {
                                this.socket.write(combined, callback);
                                this._chunkTerminatorWritten = true;
                            } else {
                                this.socket.write(latin1HeadBytes(head), callback);
                            }
                        } else {
                            this.socket.write(latin1HeadBytes(head), callback);
                        }
                        return;
                    }
                    if (this.chunkedEncoding) {
                        const prefix = `${httpToHexLower(bytes.length)}\r\n`;
                        const combined = coalesceLatin1Write(head + prefix, bytes, endChunk ? `\r\n${this._trailerTerminatorText()}` : "\r\n");
                        if (combined) {
                            this.socket.write(combined, callback);
                            if (endChunk) this._chunkTerminatorWritten = true;
                        } else {
                            this.socket.write(latin1HeadBytes(head));
                            this.socket.write(prefix);
                            this.socket.write(bytes);
                            this.socket.write("\r\n", callback);
                        }
                    } else {
                        const combined = coalesceLatin1Write(head, bytes, null);
                        if (combined) this.socket.write(combined, callback);
                        else {
                            this.socket.write(latin1HeadBytes(head));
                            this.socket.write(bytes, callback);
                        }
                    }
                    return;
                }
                if (!this.socket || this.socket.destroyed || !this.socket.writable) {
                    callback(makeNodeError(makeError, "ERR_STREAM_DESTROYED", "Socket destroyed"));
                    return;
                }
                if (bytes.length === 0) {
                    callback();
                    return;
                }
                if (this.chunkedEncoding) {
                    this.socket.write(`${httpToHexLower(bytes.length)}\r\n`);
                    this.socket.write(bytes);
                    this.socket.write("\r\n", callback);
                } else {
                    this.socket.write(bytes, callback);
                }
            }

            _final(callback) {
                if (!this.socket) {
                    this._pendingFinalCallback = callback;
                    return;
                }
                const canWrite = this.socket && !this.socket.destroyed && this.socket.writable;
                if (!this.headersSent) {
                    const head = this._computeHead(0);
                    if (this.chunkedEncoding && canWrite) {
                        const combined = coalesceLatin1Write(head, null, this._trailerTerminatorText());
                        if (combined) {
                            this.socket.write(combined, callback);
                        } else {
                            this.socket.write(latin1HeadBytes(head));
                            this.socket.write(latin1HeadBytes(this._trailerTerminatorText()), callback);
                        }
                        return;
                    }
                    if (canWrite) {
                        this.socket.write(latin1HeadBytes(head));
                    }
                    callback();
                    return;
                }
                if (this.chunkedEncoding && canWrite) {
                    if (this._chunkTerminatorWritten) {
                        this._chunkTerminatorWritten = false;
                        callback();
                        return;
                    }
                    this.socket.write(latin1HeadBytes(this._trailerTerminatorText()), callback);
                } else {
                    callback();
                }
            }

            abort() {
                if (this.aborted) return;
                this.aborted = true;
                this.emit("abort");
                this.destroy();
            }

            _destroy(err, callback) {
                if (this._socketTimeoutHandler && this.socket && typeof this.socket.removeListener === "function") {
                    this.socket.removeListener("timeout", this._socketTimeoutHandler);
                    this._socketTimeoutHandler = null;
                }
                // L2: never retain the abort listener on a long-lived signal.
                if (this._abortSignal && this._onAbort
                    && typeof this._abortSignal.removeEventListener === "function") {
                    try { this._abortSignal.removeEventListener("abort", this._onAbort); } catch { /* ignore */ }
                }
                this._abortSignal = null;
                this._onAbort = null;
                // M3: a request destroyed while queued must leave the agent
                // queue/request lists so its slot is never spent on a ghost.
                const agent = this._agent;
                if (agent && this._agentKey) {
                    const queue = agent._queues ? agent._queues[this._agentKey] : undefined;
                    if (arrayIsArray(queue)) {
                        for (let i = queue.length - 1; i >= 0; i--) {
                            if (queue[i] && queue[i].request === this) queue.splice(i, 1);
                        }
                        if (queue.length === 0) delete agent._queues[this._agentKey];
                    }
                    const reqList = agent.requests ? agent.requests[this._agentKey] : undefined;
                    if (arrayIsArray(reqList)) {
                        for (let i = reqList.length - 1; i >= 0; i--) {
                            if (reqList[i] === this) reqList.splice(i, 1);
                        }
                        if (reqList.length === 0) delete agent.requests[this._agentKey];
                    }
                    this._queued = false;
                }
                // M3: drop buffered writes/final, failing their callbacks.
                const pendingWrites = this._pendingSocketWrites;
                this._pendingSocketWrites = [];
                if (arrayIsArray(pendingWrites)) {
                    const writeErr = err || makeNodeError(makeError, "ERR_STREAM_DESTROYED", "Request destroyed");
                    for (let i = 0; i < pendingWrites.length; i++) {
                        const cb = pendingWrites[i] && pendingWrites[i].callback;
                        if (typeof cb === "function") {
                            try { cb(writeErr); } catch { /* ignore teardown errors */ }
                        }
                    }
                }
                if (this._pendingFinalCallback !== null) {
                    const finalCb = this._pendingFinalCallback;
                    this._pendingFinalCallback = null;
                    try {
                        finalCb(err || makeNodeError(makeError, "ERR_STREAM_DESTROYED", "Request destroyed"));
                    } catch { /* ignore teardown errors */ }
                }
                if (this.socket && !this._socketReleased && !this.socket.destroyed) {
                    this.socket.destroy();
                }
                callback(err);
            }

            setTimeout(timeout, callback) {
                if (typeof callback === "function") this.once("timeout", callback);
                if (!this.socket) {
                    this._deferredTimeout = timeout;
                    return this;
                }
                if (this._agentTimeoutHandler && typeof this.socket.removeListener === "function") {
                    this.socket.removeListener("timeout", this._agentTimeoutHandler);
                    this._agentTimeoutHandler = null;
                }
                if (this.socket && typeof this.socket.setTimeout === "function") {
                    if (this._socketTimeoutHandler && typeof this.socket.removeListener === "function") {
                        this.socket.removeListener("timeout", this._socketTimeoutHandler);
                    }
                    const slot = httpSocketSlotFor(this.socket, this._agent);
                    if (timeout > 0) {
                        this._socketTimeoutHandler = () => this.emit("timeout");
                        this.socket.setTimeout(timeout, this._socketTimeoutHandler);
                        if (slot) {
                            slot.timeoutArmed = true;
                            slot.timeoutValue = httpNumberCoerce(timeout);
                        }
                    } else {
                        this._socketTimeoutHandler = null;
                        this.socket.setTimeout(0);
                        if (slot) {
                            slot.timeoutArmed = false;
                            slot.timeoutValue = 0;
                        }
                    }
                }
                return this;
            }

            setNoDelay(noDelay = true) {
                if (this.socket && typeof this.socket.setNoDelay === "function") {
                    this.socket.setNoDelay(noDelay);
                    const slot = httpSocketSlotFor(this.socket, this._agent);
                    if (slot) slot.noDelaySet = Boolean(noDelay);
                }
            }

            setSocketKeepAlive(enable = false, initialDelay = 0) {
                if (this.socket && typeof this.socket.setKeepAlive === "function") {
                    this.socket.setKeepAlive(enable, initialDelay);
                }
            }
        }

        attachHttpConnection = function attachHttpConnectionHandler(server, socket) {
            if (server._httpNoDelay && typeof socket.setNoDelay === "function") socket.setNoDelay(true);
            const header = createHeaderAccumulator({ enforcePendingCap: true, maxHeaderSize: server.maxHeaderSize });
            let activeReq = null;
            let activeRes = null;
            let bodyMode = null;
            let bodyRemaining = 0;
            let chunkDecoder = null;
            let waitingForResFinish = false;
            let pausedForPipeline = false;
            let pausedForBody = false;
            let bodyPending = null;
            let parserStopped = false;
            let sawRequest = false;
            let requestBodyComplete = false;
            // Per-connection timer slots (W2-3): exact setTimeout handles
            // for timeouts < 1000 ms, plain numeric sweep deadlines for
            // timeouts >= 1000 ms (checked by the one per-server interval
            // from httpSweepRegister instead of per-request timer churn).
            const headerSlot = { exact: null, deadline: 0, fire: null };
            const requestSlot = { exact: null, deadline: 0, fire: null };
            const keepAliveSlot = { exact: null, deadline: 0, fire: null };
            let requestsServed = 0;
            let clientErrorEmitted = false;

            function armHttpTimer(callback, ms) {
                if (timersMod === null || !(ms > 0)) return null;
                const timer = timersMod.setTimeout(callback, ms);
                if (timer && typeof timer.unref === "function") timer.unref();
                return timer;
            }

            const sweepEntry = {
                registered: false,
                check(now) {
                    if (headerSlot.deadline !== 0 && now >= headerSlot.deadline) {
                        const fire = headerSlot.fire;
                        slotClear(headerSlot);
                        if (fire !== null) fire();
                    }
                    if (requestSlot.deadline !== 0 && now >= requestSlot.deadline
                        && !parserStopped && !socket.destroyed) {
                        const fire = requestSlot.fire;
                        slotClear(requestSlot);
                        if (fire !== null) fire();
                    }
                    if (keepAliveSlot.deadline !== 0 && now >= keepAliveSlot.deadline
                        && !parserStopped && !socket.destroyed) {
                        const fire = keepAliveSlot.fire;
                        slotClear(keepAliveSlot);
                        if (fire !== null) fire();
                    }
                    maybeUnregisterSweep();
                },
            };

            function maybeUnregisterSweep() {
                if (sweepEntry.registered
                    && headerSlot.deadline === 0
                    && requestSlot.deadline === 0
                    && keepAliveSlot.deadline === 0) {
                    sweepEntry.registered = false;
                    httpSweepUnregister(server, sweepEntry);
                }
            }

            function slotClear(slot) {
                if (slot.exact !== null && timersMod !== null) timersMod.clearTimeout(slot.exact);
                slot.exact = null;
                slot.deadline = 0;
                slot.fire = null;
            }

            function slotArmed(slot) {
                return slot.exact !== null || slot.deadline !== 0;
            }

            function slotArm(slot, ms, fire) {
                // Coerce first: timeouts arrive as `this.timeout` /
                // server option values that callers may set as strings
                // ('1000'); `deadline + ms` on a string would concatenate
                // instead of adding.
                const timeoutMs = httpNumberCoerce(ms);
                if (timersMod === null || !(timeoutMs > 0)) return;
                slotClear(slot);
                if (timeoutMs >= 1000) {
                    slot.deadline = httpMonotonicNowMs() + timeoutMs;
                    slot.fire = fire;
                    if (!sweepEntry.registered) {
                        sweepEntry.registered = true;
                        if (!httpSweepRegister(server, sweepEntry, httpSweepIntervalFor(timeoutMs))) {
                            slot.deadline = 0;
                            slot.fire = null;
                            slot.exact = armHttpTimer(() => {
                                slot.exact = null;
                                fire();
                            }, timeoutMs);
                        }
                    } else if (!httpSweepRegister(server, sweepEntry, httpSweepIntervalFor(timeoutMs))) {
                        slot.deadline = 0;
                        slot.fire = null;
                        slot.exact = armHttpTimer(() => {
                            slot.exact = null;
                            fire();
                        }, timeoutMs);
                    }
                    return;
                }
                slot.exact = armHttpTimer(() => {
                    slot.exact = null;
                    fire();
                }, timeoutMs);
            }

            function clearConnTimers() {
                slotClear(headerSlot);
                slotClear(requestSlot);
                slotClear(keepAliveSlot);
                maybeUnregisterSweep();
            }

            function refreshConnectionTimers() {
                if (parserStopped || socket.destroyed || httpTopWeakSetHas(httpUpgradedSockets, socket)) {
                    clearConnTimers();
                    socket._httpIdle = false;
                    return;
                }
                const receivingRequestBody = activeReq !== null && !requestBodyComplete;
                if (!receivingRequestBody && activeRes !== null && activeRes.headersSent) {
                    // Response headers are committed and the request body
                    // has fully arrived: requestTimeout must never tear
                    // down a slowly streaming response.
                    clearConnTimers();
                    socket._httpIdle = false;
                    return;
                }
                if (receivingRequestBody) {
                    // requestTimeout bounds receipt of the request body —
                    // including when the handler already sent response
                    // headers (e.g. writeHead + streaming upload) — never
                    // response generation after the body has arrived.
                    slotClear(headerSlot);
                    slotClear(keepAliveSlot);
                    socket._httpIdle = false;
                    if (!slotArmed(requestSlot)) {
                        slotArm(requestSlot, server.requestTimeout, () => {
                            sendBadRequest(408, "Request Timeout");
                        });
                    }
                    maybeUnregisterSweep();
                    return;
                }
                if (activeReq !== null || activeRes !== null) {
                    // Headers and body are fully received; a slow application
                    // handler must not receive a 408 while writing its response.
                    clearConnTimers();
                    socket._httpIdle = false;
                    return;
                }
                const awaitingHeaders = header.end < 0;
                socket._httpIdle = awaitingHeaders && header.length === 0;
                if (awaitingHeaders) {
                    if (sawRequest && header.length === 0) {
                        slotClear(requestSlot);
                        slotClear(headerSlot);
                        if (!slotArmed(keepAliveSlot)) {
                            slotArm(keepAliveSlot, server.keepAliveTimeout, () => {
                                if (!socket.destroyed) socket.destroy();
                            });
                        }
                    } else {
                        slotClear(keepAliveSlot);
                        if (!slotArmed(headerSlot)) {
                            slotArm(headerSlot, server.headersTimeout, () => {
                                sendBadRequest(408, "Request Timeout");
                            });
                        }
                        if (header.length > 0 && !slotArmed(requestSlot)) {
                            slotArm(requestSlot, server.requestTimeout, () => {
                                sendBadRequest(408, "Request Timeout");
                            });
                        } else if (header.length === 0) {
                            slotClear(requestSlot);
                        }
                    }
                } else {
                    slotClear(headerSlot);
                    slotClear(keepAliveSlot);
                    slotClear(requestSlot);
                }
                maybeUnregisterSweep();
            }

            function onServerSocketTimeout() {
                if (socket.destroyed) return;
                const serverHasListener = server.listenerCount("timeout") > 0;
                // Our own listener is always attached; any additional socket
                // listener owns the connection.
                const socketHasListener = socket.listenerCount("timeout") > 1;
                if (serverHasListener) server.emit("timeout", socket);
                if (!serverHasListener && !socketHasListener && !socket.destroyed) {
                    socket.destroy();
                }
            }

            function pauseForPipeline() {
                if (!pausedForPipeline && !parserStopped && !socket.destroyed && typeof socket.pause === "function") {
                    pausedForPipeline = true;
                    socket.pause();
                }
            }

            function resumeFromPipeline() {
                if (pausedForPipeline && !parserStopped && !socket.destroyed && typeof socket.resume === "function") {
                    pausedForPipeline = false;
                    if (!pausedForBody) socket.resume();
                }
            }

            function pushRequestBody(chunk) {
                if (activeReq.destroyed) {
                    if (!socket.destroyed) socket.destroy();
                    return false;
                }
                if (httpTryDirectDeliver(activeReq, chunk)) return true;
                if (activeReq.push(chunk)) return true;
                if (activeReq.destroyed) {
                    if (!socket.destroyed) socket.destroy();
                    return false;
                }
                pausedForBody = true;
                socket.pause();
                return false;
            }

            function feedChunked(bytes) {
                const decoder = chunkDecoder;
                const remaining = decoder.push(bytes);
                if (pausedForBody && chunkDecoder === decoder) bodyPending = remaining;
            }

            function feedFixed(bytes) {
                const take = mathMin(bodyRemaining, bytes.length);
                bodyRemaining -= take;
                if (bodyRemaining === 0) {
                    if (take > 0) {
                        const finalChunk = toBuffer(uint8ViewSlice(bytes, 0, take));
                        if (!httpTryDirectDeliver(activeReq, finalChunk)) activeReq.push(finalChunk);
                    }
                    finishRequestBody(uint8ViewSlice(bytes, take));
                } else if (take > 0) {
                    pushRequestBody(toBuffer(uint8ViewSlice(bytes, 0, take)));
                }
            }

            function readRequestBody(req) {
                if (!pausedForBody || activeReq !== req || parserStopped || socket.destroyed) return;
                pausedForBody = false;
                const pending = bodyPending;
                bodyPending = null;
                if (pending?.length > 0) feedChunked(pending);
                if (!pausedForBody && !pausedForPipeline && !parserStopped && !socket.destroyed) socket.resume();
            }

            function abortActiveRequest() {
                clearConnTimers();
                if (activeReq === null) return false;
                const req = activeReq;
                parserStopped = true;
                activeReq = null;
                activeRes = null;
                req[kRequestBodyRead] = undefined;
                bodyMode = null;
                chunkDecoder = null;
                bodyPending = null;
                header.reset();
                req.aborted = true;
                try {
                    req.emit("aborted");
                } finally {
                    req.destroy();
                    socket.destroy();
                }
                return true;
            }

            function failPendingOverflow() {
                if (parserStopped) return;
                clearConnTimers();
                parserStopped = true;
                pausedForPipeline = false;
                waitingForResFinish = false;
                header.reset();
                activeReq = null;
                activeRes = null;
                bodyMode = null;
                chunkDecoder = null;
                if (!socket.destroyed) socket.destroy();
            }

            function sendBadRequest(status, msg, err) {
                if (parserStopped) return;
                const responseHeadersSent = activeRes !== null && activeRes.headersSent;
                // Capture before nulling (M4): an in-flight request that a
                // handler is iterating (`for await (const c of req)`) must
                // be aborted/destroyed, never left hanging on a dead parser.
                const capturedReq = activeReq;
                const abortCapturedReq = () => {
                    if (capturedReq && !capturedReq.destroyed) {
                        capturedReq.aborted = true;
                        capturedReq[kRequestBodyRead] = undefined;
                        try { capturedReq.emit("aborted"); } catch { /* ignore listener errors */ }
                        // sendBadRequest owns socket teardown (or a
                        // clientError listener does); destroying the
                        // request must not race it via the socket hook.
                        capturedReq.complete = true;
                        try {
                            capturedReq.destroy(err || makeNodeError(makeError, "ECONNRESET", "aborted"));
                        } catch { /* ignore teardown errors */ }
                    }
                };
                clearConnTimers();
                parserStopped = true;
                pausedForPipeline = false;
                waitingForResFinish = false;
                header.reset();
                activeReq = null;
                activeRes = null;
                bodyMode = null;
                chunkDecoder = null;
                if (socket.destroyed) {
                    abortCapturedReq();
                    return;
                }
                if (!clientErrorEmitted && server.listenerCount("clientError") > 0) {
                    clientErrorEmitted = true;
                    const clientErr = err || makeNodeError(
                        makeError,
                        status === 431 ? "HPE_HEADER_OVERFLOW" : "HPE_INVALID_REQUEST_LINE",
                        `${status} ${msg}`,
                    );
                    try {
                        server.emit("clientError", clientErr, socket);
                    } catch {
                        if (!socket.destroyed) socket.destroy();
                    }
                    // A clientError listener owns the socket from here
                    // (Node semantics): skip the default response.
                    abortCapturedReq();
                    return;
                }
                if (responseHeadersSent || socket.writable === false) {
                    // Never write a second response once headers are on the
                    // wire; a non-writable socket is already gone.
                    abortCapturedReq();
                    socket.destroy();
                    return;
                }
                const finish = () => {
                    abortCapturedReq();
                    if (!socket.destroyed) socket.destroy();
                };
                // Bounded teardown: a peer that stops reading must never keep
                // the socket pinned behind a pending 408 write.
                const forceTimer = armHttpTimer(finish, 500);
                const done = () => {
                    if (forceTimer !== null && timersMod !== null) timersMod.clearTimeout(forceTimer);
                    finish();
                };
                try {
                    socket.write(
                        `HTTP/1.1 ${status} ${msg}\r\nConnection: close\r\nContent-Length: 0\r\n\r\n`,
                        done,
                    );
                } catch {
                    if (forceTimer !== null && timersMod !== null) timersMod.clearTimeout(forceTimer);
                    finish();
                }
            }

            function finishRequestBody(leftover, trailerLines) {
                requestBodyComplete = true;
                if (activeReq) {
                    try { applyTrailersToMessage(activeReq, trailerLines); } catch { /* validated by decoder */ }
                    activeReq[kRequestBodyRead] = undefined;
                    activeReq.complete = true;
                    activeReq.push(null);
                }
                activeReq = null;
                bodyMode = null;
                chunkDecoder = null;
                header.reset();
                if (leftover && leftover.length > 0) {
                    header.push(leftover);
                }
                if (header.pendingOverflow) {
                    failPendingOverflow();
                    return;
                }
                if (activeRes && activeRes.writableFinished) {
                    const keep = activeRes.shouldKeepAlive;
                    activeRes = null;
                    if (!keep) {
                        parserStopped = true;
                        pausedForPipeline = false;
                        header.reset();
                    } else {
                        if (header.length > 0) {
                            processBuffer();
                        }
                        if (!parserStopped && !socket.destroyed && !(activeRes !== null && header.end >= 0)) {
                            resumeFromPipeline();
                        }
                    }
                    refreshConnectionTimers();
                } else {
                    waitingForResFinish = true;
                    if (activeRes !== null && (header.end >= 0 || isHeaderOverflow(header))) {
                        pauseForPipeline();
                    }
                    refreshConnectionTimers();
                }
            }

            function processBuffer() {
                while (!parserStopped && !socket.destroyed && activeReq === null && activeRes === null) {
                    if (isHeaderOverflow(header)) {
                        sendBadRequest(431, "Request Header Fields Too Large", makeNodeError(makeError, "HPE_HEADER_OVERFLOW", "HTTP request headers exceed maxHeaderSize"));
                        return;
                    }
                    if (header.end < 0) {
                        return;
                    }
                    const joined = header.join();
                    const termEnd = header.end;
                    header.reset();
                    const headText = latin1DecodeFast(joined, 0, termEnd - 3);
                    const lines = httpSplit(headText, "\r\n");
                    const reqLine = lines.length > 0 ? lines[0] : "";
                    const parsedLine = httpParseRequestLine(reqLine);
                    if (!parsedLine) {
                        sendBadRequest(400, "Bad Request", makeNodeError(makeError, "HPE_INVALID_REQUEST_LINE", "Invalid HTTP request line"));
                        return;
                    }
                    let parsed;
                    let framing;
                    let upgrade;
                    try {
                        parsed = parseRawHeaderLines(lines, 1);
                        if (server.maxHeadersCount !== null && server.maxHeadersCount !== undefined
                            && lines.length - 1 > server.maxHeadersCount) {
                            throw makeNodeError(makeError, "HPE_HEADER_OVERFLOW", "HTTP request headers exceed maxHeadersCount");
                        }
                        // CONNECT framing is validated like every other
                        // method (never skipped), then rejected below.
                        framing = resolveFramingMode(parsed);
                        if (parsedLine.method === "CONNECT"
                            && (hasOwn(parsed.headers, "content-length") || hasOwn(parsed.headers, "transfer-encoding"))) {
                            throw makeNodeError(makeError, "HPE_UNEXPECTED_CONTENT_LENGTH", "CONNECT request must not carry Content-Length or Transfer-Encoding");
                        }
                        upgrade = wantsUpgrade(parsed.headers);
                    } catch (parseErr) {
                        sendBadRequest(400, "Bad Request", parseErr);
                        return;
                    }

                    const httpVersion = `${parsedLine.major}.${parsedLine.minor}`;
                    if (httpVersion === "1.1") {
                        // RFC 9112 §3.2: duplicated Host fields are a 400,
                        // never comma-joined into an ambiguous authority.
                        const distinctHost = parsed.headersDistinct ? parsed.headersDistinct.host : undefined;
                        if (arrayIsArray(distinctHost) && distinctHost.length > 1) {
                            sendBadRequest(400, "Bad Request", makeNodeError(makeError, "HPE_INVALID_HEADER_TOKEN", "Duplicate Host header"));
                            return;
                        }
                    }
                    if (server.requireHostHeader !== false && httpVersion === "1.1") {
                        const hostVal = parsed.headers.host;
                        if (typeof hostVal !== "string" || httpTrimOws(hostVal) === "") {
                            sendBadRequest(400, "Bad Request", makeNodeError(makeError, "HPE_MISSING_HOST_HEADER", "HTTP/1.1 request missing Host header"));
                            return;
                        }
                    }
                    if (upgrade && (httpVersion !== "1.1" || framing.mode === "chunked" || framing.length > 0)) {
                        sendBadRequest(400, "Bad Request");
                        return;
                    }
                    let expectKind = null;
                    const expectRaw = parsed.headers["expect"];
                    if (typeof expectRaw === "string") {
                        const expectVal = stringToLowerCase(httpTrimOws(expectRaw));
                        if (expectVal === "100-continue") expectKind = "continue";
                        else if (expectVal.length > 0) expectKind = "other";
                    }
                    if (expectKind === "other" && server.listenerCount("checkExpectation") === 0) {
                        sendBadRequest(417, "Expectation Failed");
                        return;
                    }
                    sawRequest = true;
                    requestBodyComplete = false;
                    const IncomingCtor = typeof server._httpIncomingMessageCtor === "function"
                        ? server._httpIncomingMessageCtor
                        : IncomingMessage;
                    const req = new IncomingCtor(socket);
                    // Internal error sink (mirrors the ServerResponse sink
                    // below): parser-driven aborts destroy the request with
                    // an error; user 'error' listeners still observe it,
                    // but a handler with none must not crash the process.
                    req.on("error", () => {});
                    req.method = parsedLine.method;
                    req.url = parsedLine.target;
                    req.httpVersion = httpVersion;
                    req.httpVersionMajor = parsedLine.major;
                    req.httpVersionMinor = parsedLine.minor;
                    req.headers = parsed.headers;
                    req.rawHeaders = parsed.rawHeaders;
                    req.headersDistinct = parsed.headersDistinct;

                    const bodyStart = uint8ViewSlice(joined, termEnd + 1);
                    if (parsedLine.method === "CONNECT") {
                        clearConnTimers();
                        parserStopped = true;
                        pausedForPipeline = false;
                        pausedForBody = false;
                        socket.removeListener("data", onData);
                        socket.removeListener("end", onEnd);
                        socket.removeListener("close", abortActiveRequest);
                        socket.removeListener("error", onSocketError);
                        socket.removeListener("timeout", onServerSocketTimeout);
                        if (typeof socket.setTimeout === "function") socket.setTimeout(0);
                        if (server.listenerCount("connect") === 0) {
                            socket.destroy();
                            return;
                        }
                        req.complete = true;
                        req.push(null);
                        httpTopWeakSetAdd(httpUpgradedSockets, socket);
                        socket.pause();
                        server.emit("connect", req, socket, toBuffer(bodyStart));
                        return;
                    }
                    if (upgrade) {
                        // Nothing after the header boundary belongs to the HTTP parser.
                        // In particular, head may contain raw protocol bytes, not text.
                        clearConnTimers();
                        parserStopped = true;
                        pausedForPipeline = false;
                        pausedForBody = false;
                        socket.removeListener("data", onData);
                        socket.removeListener("end", onEnd);
                        socket.removeListener("close", abortActiveRequest);
                        socket.removeListener("error", onSocketError);
                        socket.removeListener("timeout", onServerSocketTimeout);
                        if (typeof socket.setTimeout === "function") socket.setTimeout(0);
                        if (server.listenerCount("upgrade") === 0) {
                            socket.destroy();
                            return;
                        }
                        req.upgrade = true;
                        req.complete = true;
                        req.push(null);
                        // Clear explicit flow without draining pending bytes. A data
                        // listener, read(), or resume() from the new owner can take over.
                        httpTopWeakSetAdd(httpUpgradedSockets, socket);
                        socket.pause();
                        server.emit("upgrade", req, socket, toBuffer(bodyStart));
                        return;
                    }

                    req[kRequestBodyRead] = () => readRequestBody(req);
                    const ServerResponseCtor = typeof server._httpServerResponseCtor === "function"
                        ? server._httpServerResponseCtor
                        : ServerResponse;
                    const res = new ServerResponseCtor(req);
                    // Internal error sink (mirrors Node): response write
                    // failures after a peer reset route through the socket
                    // error handler instead of emitting an unhandled
                    // "error" on the response when no user listener exists.
                    res.on("error", (err) => onSocketError(err));
                    requestsServed += 1;
                    if (server.maxRequestsPerSocket > 0 && requestsServed >= server.maxRequestsPerSocket) {
                        res.shouldKeepAlive = false;
                    }
                    res._onHeadersSent = () => {
                        if (activeRes === res) refreshConnectionTimers();
                    };
                    activeReq = req;
                    activeRes = res;
                    waitingForResFinish = false;

                    res.once("finish", () => {
                        if (activeReq === req && req.readableFlowing === null) req.resume();
                        if (waitingForResFinish && activeRes === res) {
                            const keep = res.shouldKeepAlive;
                            activeRes = null;
                            waitingForResFinish = false;
                            if (!keep) {
                                parserStopped = true;
                                pausedForPipeline = false;
                                header.reset();
                            } else {
                                if (header.length > 0) {
                                    processBuffer();
                                }
                                if (!parserStopped && !socket.destroyed && !(activeRes !== null && header.end >= 0)) {
                                    resumeFromPipeline();
                                }
                            }
                            refreshConnectionTimers();
                        }
                    });

                    let requestEvent = "request";
                    if (expectKind === "continue") {
                        if (server.listenerCount("checkContinue") > 0) {
                            requestEvent = "checkContinue";
                        } else {
                            res.writeContinue();
                        }
                    } else if (expectKind === "other") {
                        requestEvent = "checkExpectation";
                    }
                    server.emit(requestEvent, req, res);

                    if (framing.mode === "chunked") {
                        bodyMode = "chunked";
                        chunkDecoder = createChunkedBodyDecoder(
                            pushRequestBody,
                            (leftover, trailerLines) => finishRequestBody(leftover, trailerLines),
                            (chunkErr) => sendBadRequest(400, "Bad Request", chunkErr),
                            server.maxHeaderSize,
                        );
                        if (bodyStart.length > 0) feedChunked(bodyStart);
                        if (activeReq !== null) return;
                    } else if (framing.mode === "length") {
                        bodyMode = "length";
                        bodyRemaining = framing.length;
                        feedFixed(bodyStart);
                        if (activeReq !== null) return;
                    } else {
                        finishRequestBody(bodyStart);
                    }
                }
            }

            function onData(chunk) {
                if (parserStopped) return;
                const bytes = chunk instanceof makeUint8Array ? chunk : toBytes(chunk, "utf8");
                if (activeReq === null) {
                    header.push(bytes);
                    if (header.pendingOverflow) {
                        failPendingOverflow();
                        return;
                    }
                    if (activeRes === null) {
                        if (isHeaderOverflow(header)) {
                            sendBadRequest(431, "Request Header Fields Too Large", makeNodeError(makeError, "HPE_HEADER_OVERFLOW", "HTTP request headers exceed maxHeaderSize"));
                            return;
                        }
                        processBuffer();
                        if (!parserStopped && !socket.destroyed && !(activeRes !== null && header.end >= 0)) {
                            resumeFromPipeline();
                        }
                    } else if (header.end >= 0 || isHeaderOverflow(header)) {
                        pauseForPipeline();
                    }
                } else if (bodyMode === "chunked") {
                    feedChunked(bytes);
                } else if (bodyMode === "length") {
                    feedFixed(bytes);
                }
                refreshConnectionTimers();
            }

            let errorHandled = false;
            function onSocketError(err) {
                clearConnTimers();
                const alreadyResponded = parserStopped || (activeRes !== null && activeRes.headersSent);
                if (!abortActiveRequest()) {
                    parserStopped = true;
                    pausedForPipeline = false;
                    pausedForBody = false;
                    waitingForResFinish = false;
                    activeRes = null;
                    bodyMode = null;
                    chunkDecoder = null;
                    bodyPending = null;
                    header.reset();
                }
                if (errorHandled) return;
                errorHandled = true;
                if (!clientErrorEmitted && server.listenerCount("clientError") > 0) {
                    clientErrorEmitted = true;
                    server.emit("clientError", err, socket);
                } else if (!socket.destroyed) {
                    if (
                        alreadyResponded
                        || !socket.writable
                        || (err && (err.code === "ECONNRESET" || err.code === "EPIPE" || err.code === "ECONNABORTED"))
                    ) {
                        socket.destroy();
                    } else {
                        socket.end("HTTP/1.1 400 Bad Request\r\nConnection: close\r\n\r\n", () => {
                            if (!socket.destroyed) socket.destroy();
                        });
                    }
                }
            }

            function onEnd() {
                clearConnTimers();
                if (!abortActiveRequest() && activeRes === null && !socket.destroyed) {
                    if (header.length > 0) socket.destroy();
                    else socket.end();
                }
            }
            socket.on("data", onData);
            socket.on("end", onEnd);
            socket.on("close", abortActiveRequest);
            socket.on("error", onSocketError);
            socket.on("timeout", onServerSocketTimeout);
            if (server.timeout > 0 && typeof socket.setTimeout === "function") {
                socket.setTimeout(server.timeout);
            }
            refreshConnectionTimers();
        };

        class HttpServer extends netMod.Server {
            constructor(options, requestListener) {
                let opts = {};
                let listener = requestListener;
                if (typeof options === "function") {
                    listener = options;
                } else if (options && typeof options === "object") {
                    opts = options;
                }
                super(opts);
                this._httpNoDelay = ownOpt(opts, "noDelay") !== false;
                this.timeout = 0;
                const keepAliveTimeout = ownOpt(opts, "keepAliveTimeout");
                const headersTimeout = ownOpt(opts, "headersTimeout");
                const requestTimeout = ownOpt(opts, "requestTimeout");
                this.keepAliveTimeout = keepAliveTimeout === undefined ? 5000 : httpNumberCoerce(keepAliveTimeout);
                this.headersTimeout = headersTimeout === undefined ? 60000 : httpNumberCoerce(headersTimeout);
                this.requestTimeout = requestTimeout === undefined ? 300000 : httpNumberCoerce(requestTimeout);
                this.maxHeadersCount = ownOpt(opts, "maxHeadersCount") ?? null;
                this.requireHostHeader = ownOpt(opts, "requireHostHeader") !== false;
                this.maxRequestsPerSocket = ownOpt(opts, "maxRequestsPerSocket") ?? 0;
                {
                    const maxHeaderSizeOpt = ownOpt(opts, "maxHeaderSize");
                    this.maxHeaderSize = maxHeaderSizeOpt === undefined ? HTTP_MAX_HEADER_SIZE : httpNumberCoerce(maxHeaderSizeOpt);
                }
                this._httpIncomingMessageCtor = ownOpt(opts, "IncomingMessage");
                this._httpServerResponseCtor = ownOpt(opts, "ServerResponse");
                if (typeof listener === "function") {
                    // Do not freeze a createServer-time ALS snapshot. request listeners
                    // run in the accept/data continuation that emits "request".
                    this.on("request", listener);
                }
                this.on("connection", (socket) => {
                    attachHttpConnection(this, socket);
                });
                // Stop the coarse sweep only once the server is fully
                // closed: net emits "close" when the connection set is
                // empty, so active connections keep their header/request
                // deadlines firing while close() drains them. (The sweep
                // also stops itself when its entry set drains.) A plain
                // `on` (not `once`) covers listen-after-close cycles.
                this.on("close", () => {
                    httpSweepStop(this);
                });
            }

            setTimeout(msecs = 120000, callback) {
                this.timeout = msecs;
                if (typeof callback === "function") {
                    this.on("timeout", callback);
                }
                if (this._connections) {
                    httpSetForEach(this._connections, (socket) => {
                        if (socket && typeof socket.setTimeout === "function") {
                            socket.setTimeout(msecs);
                        }
                    });
                }
                return this;
            }

            closeAllConnections() {
                closeAllHttpConnections(this);
            }

            closeIdleConnections() {
                closeIdleHttpConnections(this);
            }

            [Symbol.asyncDispose]() {
                return new Promise((resolve) => {
                    try {
                        this.close(() => resolve());
                    } catch {
                        resolve();
                    }
                });
            }

            close(cb) {
                // Do not stop the sweep here: connections still draining
                // need their header/request timeouts to keep firing until
                // they finish or close. The constructor's "close" listener
                // stops the sweep once connections are gone.
                httpSetForEach(this._connections, (socket) => {
                    if (socket._httpIdle) socket.destroy();
                });
                return super.close(cb);
            }
        }

        function httpCreateServerFn(options, requestListener) {
            return new HttpServer(options, requestListener);
        }

        function httpRequestFn(urlOrOpts, optsOrCb, maybeCb) {
            return new ClientRequest(urlOrOpts, optsOrCb, maybeCb, {
                protocol: "http:",
                port: 80,
                agent: globalHttpAgent,
            });
        }

        function httpGetFn(urlOrOpts, optsOrCb, maybeCb) {
            const req = httpRequestFn(urlOrOpts, optsOrCb, maybeCb);
            req.end();
            return req;
        }

        httpMod = objectFreeze({
            Agent,
            ClientRequest,
            IncomingMessage,
            METHODS: HTTP_METHODS,
            OutgoingMessage,
            STATUS_CODES: HTTP_STATUS_CODES,
            Server: HttpServer,
            ServerResponse,
            createServer: httpCreateServerFn,
            get: httpGetFn,
            globalAgent: globalHttpAgent,
            maxHeaderSize: HTTP_MAX_HEADER_SIZE,
            request: httpRequestFn,
            validateHeaderName: validateHeaderNameFn,
            validateHeaderValue: validateHeaderValueFn,
        });
    }
