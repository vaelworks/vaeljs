    "use strict";

    const objectCreate = Object.create;
    const objectDefineProperty = Object.defineProperty;
    const objectFreeze = Object.freeze;
    const objectKeys = Object.keys;
    const objectPrototype = Object.prototype;
    const getOwnPropertyDescriptor = Object.getOwnPropertyDescriptor;
    const objectGetPrototypeOf = Object.getPrototypeOf;
    const arrayIsArray = Array.isArray;
    const symbolIterator = Symbol.iterator;
    const symbolToStringTag = Symbol.toStringTag;
    const makeUint8Array = Uint8Array;
    const makeUint16Array = Uint16Array;
    const makeWeakMap = WeakMap;
    const makeSet = Set;
    const makeTypeError = TypeError;
    const makeRangeError = RangeError;
    const makeError = Error;
    const makeBoolean = Boolean;
    const makeInt32Array = Int32Array;
    const numberIsInteger = Number.isInteger;
    const mathTrunc = Math.trunc;
    const reflectApplyIntrinsic = Reflect.apply;
    const fnCall = Function.prototype.call;
    const fnBind = Function.prototype.bind;
    const fnCallBind = (fn) => reflectApplyIntrinsic(fnBind, fnCall, [fn]);
    const hasOwn = fnCallBind(Object.prototype.hasOwnProperty);
    const weakMapGet = fnCallBind(WeakMap.prototype.get);
    const weakMapSet = fnCallBind(WeakMap.prototype.set);
    const stringCoerce = String;
    const stringToUpperCase = fnCallBind(String.prototype.toUpperCase);
    const stringToLowerCase = fnCallBind(String.prototype.toLowerCase);
    const stringTrim = fnCallBind(String.prototype.trim);
    const stringReplace = fnCallBind(String.prototype.replace);
    const stringSlice = fnCallBind(String.prototype.slice);
    const stringIndexOf = fnCallBind(String.prototype.indexOf);
    const stringStartsWith = fnCallBind(String.prototype.startsWith);
    const stringCharCodeAt = fnCallBind(String.prototype.charCodeAt);
    const stringCodePointAt = fnCallBind(String.prototype.codePointAt);
    const stringFromCharCode = String.fromCharCode;
    const stringFromCodePoint = String.fromCodePoint;
    const stringLastIndexOf = fnCallBind(String.prototype.lastIndexOf);
    const arrayJoin = fnCallBind(Array.prototype.join);
    const stringifyCryptoJson = JSON.stringify;

    const typedArrayProto = Object.getPrototypeOf(makeUint8Array.prototype);
    const getter = (proto, key) => fnCallBind(getOwnPropertyDescriptor(proto, key).get);
    const taBufferOf = getter(typedArrayProto, "buffer");
    const taByteOffsetOf = getter(typedArrayProto, "byteOffset");
    const taByteLengthOf = getter(typedArrayProto, "byteLength");
    const taTagOf = getter(typedArrayProto, Symbol.toStringTag);
    const typedArraySet = fnCallBind(typedArrayProto.set);
    const typedArrayFill = fnCallBind(typedArrayProto.fill);
    const dvBufferOf = getter(DataView.prototype, "buffer");
    const dvByteOffsetOf = getter(DataView.prototype, "byteOffset");
    const dvByteLengthOf = getter(DataView.prototype, "byteLength");
    const abByteLengthOf = getter(ArrayBuffer.prototype, "byteLength");
    // `let`, not `const`: this IIFE also evaluates inside the V8
    // snapshot creator at build time, where the `SharedArrayBuffer`
    // global is absent, so the capture is retried by
    // `captureSabByteLengthOf` when the installer runs in the real
    // runtime realm (still bootstrap, before any user code).
    let sabByteLengthOf = typeof SharedArrayBuffer === "function"
        ? getter(SharedArrayBuffer.prototype, "byteLength") : null;

    function captureSabByteLengthOf() {
        if (sabByteLengthOf !== null) return;
        if (typeof SharedArrayBuffer !== "function") return;
        try {
            sabByteLengthOf = getter(SharedArrayBuffer.prototype, "byteLength");
        } catch {
            sabByteLengthOf = null;
        }
    }

    function ownOpt(obj, key) {
        return hasOwn(obj, key) ? obj[key] : undefined;
    }

    function defineDataProp(obj, name, value) {
        objectDefineProperty(obj, name, { __proto__: null, value, writable: true, enumerable: true, configurable: true });
    }

    function encodingError(Ctor, code, message) {
        const error = new Ctor(message);
        defineDataProp(error, "code", code);
        return error;
    }

    function isRealArrayBuffer(value) {
        try { abByteLengthOf(value); return true; } catch {}
        if (sabByteLengthOf) {
            try { sabByteLengthOf(value); return true; } catch {}
        }
        return false;
    }

    function readViewSlice(value) {
        if (value === null || typeof value !== "object") return null;
        if (taTagOf(value) !== undefined) {
            return new makeUint8Array(taBufferOf(value), taByteOffsetOf(value), taByteLengthOf(value));
        }
        try {
            return new makeUint8Array(dvBufferOf(value), dvByteOffsetOf(value), dvByteLengthOf(value));
        } catch {
            return null;
        }
    }

    function copyBytes(bytes) {
        const out = new makeUint8Array(taByteLengthOf(bytes));
        typedArraySet(out, bytes);
        return out;
    }

    function toArrayBufferCopy(bytes) {
        return taBufferOf(copyBytes(bytes));
    }

    function defineGlobal(name, value) {
        objectDefineProperty(globalThis, name, { __proto__: null, value, writable: true, configurable: true });
    }

    // W2-4: `url_pattern.js` (123 KB) is no longer part of this bundle.
    // It is fetched from the host on first URLPattern access and
    // evaluated with the realm's pristine indirect eval (captured here,
    // before guest code can replace the global `eval`). The factory
    // receives bootstrap-captured intrinsics via `urlPatternCaps`, so
    // guest poisoning of `Object`/`Reflect`/`Function.prototype`
    // before first access cannot hijack construction.
    // Calling through this variable (not the `eval` identifier) makes
    // the call an indirect eval, as with the `(0, eval)` idiom.
    const indirectEval = eval;
    const urlPatternCaps = objectFreeze({
        __proto__: null,
        fnCallBind, makeTypeError, makeRangeError, getOwnPropertyDescriptor,
        objectDefineProperty, objectCreate, objectGetPrototypeOf, hasOwn,
        weakMapGet, weakMapSet, stringCoerce, stringSlice,
        stringToLowerCase, stringToUpperCase, stringCharCodeAt,
        stringCodePointAt, stringFromCodePoint, stringLastIndexOf,
        makeWeakMap, makeBoolean, makeInt32Array, symbolToStringTag,
        objectPrototype, defineDataProp,
    });

    function installWebPlatform(host, allowCrypto) {
        captureSabByteLengthOf();
        const encoding = createTextEncoding(host.encodeUtf8, host.decodeUtf8, host.maxTextDecodeBytes);
        defineGlobal("TextEncoder", encoding.TextEncoder);
        defineGlobal("TextDecoder", encoding.TextDecoder);

        let url;
        let getSearchParamsEntries;
        let resolveObjectURL;
        let bindObjectUrlHooks;
        if (host.urlParse && host.urlUpdate) {
            const createdUrl = createUrl(host.urlParse, host.urlUpdate);
            // Lazy URLPattern (W2-4): source + factory materialize on
            // first access, whichever surface (global / `url` object /
            // `node:url` re-export) is touched first.
            let cachedUrlPatternFactory = null;
            let cachedUrlPatternCtor = null;
            function loadUrlPattern() {
                if (cachedUrlPatternCtor !== null) return cachedUrlPatternCtor;
                if (typeof host.urlPatternSource !== "function") return undefined;
                if (cachedUrlPatternFactory === null) {
                    const src = host.urlPatternSource();
                    if (typeof src !== "string" || src.length === 0) return undefined;
                    cachedUrlPatternFactory = indirectEval("(" + src + ")");
                }
                cachedUrlPatternCtor = cachedUrlPatternFactory(createdUrl.URL, urlPatternCaps).URLPattern;
                return cachedUrlPatternCtor;
            }
            url = objectCreate(null);
            defineDataProp(url, "URL", createdUrl.URL);
            defineDataProp(url, "URLSearchParams", createdUrl.URLSearchParams);
            objectDefineProperty(url, "URLPattern", {
                __proto__: null, enumerable: true, configurable: true,
                get() { return loadUrlPattern(); },
            });
            objectFreeze(url);
            getSearchParamsEntries = createdUrl.getSearchParamsEntries;
            // Private object-URL registry hooks: only the trusted
            // `node:buffer` factory (which owns the Blob brand) binds
            // them; never published on `globalThis`.
            resolveObjectURL = createdUrl.resolveObjectURL;
            bindObjectUrlHooks = createdUrl.bindObjectUrlHooks;
            defineGlobal("URL", url.URL);
            defineGlobal("URLSearchParams", url.URLSearchParams);
            // Lazy global: accessor until first access, then the exact
            // data descriptor `defineGlobal` would install (writable,
            // non-enumerable, configurable). Assignment before first
            // access stores the value without loading the source.
            {
                const existingPattern = getOwnPropertyDescriptor(globalThis, "URLPattern");
                if (!existingPattern || existingPattern.configurable !== false) {
                    let patternLoaded = false;
                    let patternCached;
                    objectDefineProperty(globalThis, "URLPattern", {
                        __proto__: null, enumerable: false, configurable: true,
                        get() {
                            if (!patternLoaded) {
                                patternLoaded = true;
                                patternCached = loadUrlPattern();
                                try {
                                    if (patternCached === undefined) {
                                        delete globalThis.URLPattern;
                                    } else {
                                        objectDefineProperty(globalThis, "URLPattern", {
                                            __proto__: null, value: patternCached,
                                            writable: true, enumerable: false, configurable: true,
                                        });
                                    }
                                } catch (_err) {}
                            }
                            return patternCached;
                        },
                        set(next) {
                            patternLoaded = true;
                            patternCached = next;
                            try {
                                objectDefineProperty(globalThis, "URLPattern", {
                                    __proto__: null, value: next,
                                    writable: true, enumerable: false, configurable: true,
                                });
                            } catch (_err) {}
                        },
                    });
                }
            }
        }

        const __platformResult = {
            encoding,
            url,
            getSearchParamsEntries,
            resolveObjectURL,
            bindObjectUrlHooks,
            toArrayBufferCopy,
            createCrypto(extended) {
                if (!allowCrypto) return undefined;
                const web = createCrypto(host, extended);
                defineGlobal("Crypto", web.Crypto);
                defineGlobal("CryptoKey", web.CryptoKey);
                defineGlobal("SubtleCrypto", web.SubtleCrypto);
                objectDefineProperty(globalThis, "crypto", {
                    __proto__: null, get: () => web.webcryptoMod, enumerable: true, configurable: true,
                });
                return web;
            },
        };
        // Snapshot restore hook: the build-time realm has no
        // `SharedArrayBuffer` global, so `sabByteLengthOf` may still
        // be null for a prebuilt platform; the Phase-B binder calls
        // this (non-enumerable) to capture it in the real realm.
        objectDefineProperty(__platformResult, "__vaelCaptureSabByteLengthOf", {
            __proto__: null, value: captureSabByteLengthOf, writable: false, enumerable: false, configurable: true,
        });
        return __platformResult;
    }
