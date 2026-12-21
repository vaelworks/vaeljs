            const core = globalThis.Deno && globalThis.Deno.core;
            const setPromiseHooks = core && core.setPromiseHooks;
            if (typeof setPromiseHooks !== "function" || typeof carrier.adopt !== "function") {
                return carrier;
            }
            const freeze = Object.freeze;
            const create = Object.create;
            const WeakMapCtor = WeakMap;
            const weakMapGet = Function.prototype.call.bind(WeakMap.prototype.get);
            const weakMapSet = Function.prototype.call.bind(WeakMap.prototype.set);
            const arrayPush = Function.prototype.call.bind(Array.prototype.push);
            const subs = [];
            const states = new WeakMapCtor();
            let stackTop = null;
            const registry = {
                __proto__: null,
                __vaelHookInstalled: true,
                register(capture, restore, _isActive, resolve) {
                    if (typeof capture !== "function" || typeof restore !== "function") return;
                    arrayPush(subs, { __proto__: null, capture, restore, resolve });
                },
                __resolve(promise) {
                    if (subs.length === 0) return;
                    let m = null;
                    try {
                        m = weakMapGet(states, promise);
                    } catch {
                        m = null;
                    }
                    if (!m) return;
                    for (let i = 0; i < subs.length; i += 1) {
                        const resolve = subs[i].resolve;
                        if (typeof resolve !== "function") continue;
                        try {
                            resolve(m[i]);
                        } catch {
                            // A failing subscriber must not block the others.
                        }
                    }
                },
                __init(promise) {
                    if (subs.length === 0) return;
                    const m = create(null);
                    for (let i = 0; i < subs.length; i += 1) {
                        try {
                            m[i] = subs[i].capture();
                        } catch {
                            m[i] = undefined;
                        }
                    }
                    try {
                        weakMapSet(states, promise, m);
                    } catch {
                        // Non-object promises cannot carry context; ignore.
                    }
                },
                __before(promise) {
                    if (subs.length === 0) {
                        stackTop = { __proto__: null, prevs: null, count: 0, prev: stackTop };
                        return;
                    }
                    let m = null;
                    try {
                        m = weakMapGet(states, promise);
                    } catch {
                        m = null;
                    }
                    if (!m) {
                        stackTop = { __proto__: null, prevs: null, count: 0, prev: stackTop };
                        return;
                    }
                    const prevs = create(null);
                    for (let i = 0; i < subs.length; i += 1) {
                        try {
                            prevs[i] = subs[i].restore(m[i]);
                        } catch {
                            prevs[i] = undefined;
                        }
                    }
                    stackTop = { __proto__: null, prevs, count: subs.length, prev: stackTop };
                },
                __after() {
                    const node = stackTop;
                    if (!node) return;
                    stackTop = node.prev;
                    const prevs = node.prevs;
                    if (!prevs) return;
                    for (let i = node.count - 1; i >= 0; i -= 1) {
                        try {
                            subs[i].restore(prevs[i]);
                        } catch {
                            // Isolate a failing hook from the others.
                        }
                    }
                },
            };
            freeze(registry);
            carrier.adopt(registry);
            setPromiseHooks(
                (promise) => registry.__init(promise),
                (promise) => registry.__before(promise),
                () => registry.__after(),
                (promise) => registry.__resolve(promise),
            );
            return carrier;
