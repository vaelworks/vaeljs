function __vaelSnapCjsBootstrap(capabilityToken, rootArg, opsArg, intrinsicsArg, opImportSyncArg, nativeGetBuiltinArg, NativeErrorArg, NativeStringArg, opImportSyncWithSourceArg) {
  // W5-1: the lazy wiring captures the root, ops, pristine intrinsics,
  // and the native builtin lookup before any guest code runs and passes
  // them in, because construction may now happen on first use — after
  // the bootstrap root global and `Deno` have been removed and guest
  // code may have run. The global fallbacks keep the eager call shape
  // intact for any other caller.
  const root = rootArg ?? globalThis.__vaelNativeNodeModules;
  const processMod = root["node:process"];
  const ops = opsArg ?? Deno.core.ops;
  const NativeError = NativeErrorArg ?? Error;
  const NativeString = NativeStringArg ?? String;
  const objectDefineProperty = intrinsicsArg?.objectDefineProperty ?? Object.defineProperty;
  // Capture the native builtin lookup once, before user code. The factory and
  // `runtime.getBuiltinModule` must not re-read `process.getBuiltinModule` on
  // every call: a guest mutation could otherwise authorize a non-builtin for
  // the root require() or substitute a value another caller sees.
  const builtinLookup = nativeGetBuiltinArg ?? processMod.getBuiltinModule;
  const reflectApply = intrinsicsArg?.reflectApply ?? Reflect.apply;
  const getBuiltin = (id) => reflectApply(builtinLookup, processMod, [id]);
  // Captured before deletion. User and npm code must not be able to call
  // `Deno.core.ops.op_import_sync("vael:fs")` or `op_import_sync_with_source`.
  // W5-1: when the lazy wiring captured them pre-guest, prefer those
  // captures — a construction reentered from a lazy-group build could
  // otherwise observe the already-deleted slots on the outer construction.
  const opImportSync = opImportSyncArg ?? ops.op_import_sync;
  const opImportSyncWithSource = opImportSyncWithSourceArg ?? ops.op_import_sync_with_source;
  // Delete directly by literal key (never iterate a live array, whose
  // iterator a guest could have replaced). Both slots were captured
  // above before deletion; the wiring already deleted them pre-guest,
  // so these checks are no-ops on the lazy path and fail closed here
  // for any eager caller.
  if ("op_import_sync" in ops) {
    if (delete ops.op_import_sync !== true || typeof ops.op_import_sync !== "undefined" || "op_import_sync" in ops) {
      throw new NativeError("cannot delete Deno.core.ops.op_import_sync");
    }
  }
  if ("op_import_sync_with_source" in ops) {
    if (delete ops.op_import_sync_with_source !== true || typeof ops.op_import_sync_with_source !== "undefined" || "op_import_sync_with_source" in ops) {
      throw new NativeError("cannot delete Deno.core.ops.op_import_sync_with_source");
    }
  }
  const factory = __FACTORY__;
  function throwCoded(result) {
    if (result && result.error === true) {
      const err = new NativeError(result.message || "cjs host error");
      err.code = result.code || "ERR_UNSUPPORTED";
      throw err;
    }
    return result;
  }
  const runtime = factory({
    resolveCjs(parent, spec) {
      return throwCoded(ops.op_npm_cjs_resolve(capabilityToken, parent, spec));
    },
    requireEsm(id) {
      throwCoded(ops.op_npm_cjs_prepare_require_esm(capabilityToken, id));
      try {
        return opImportSync(id);
      } catch (err) {
        if (err && typeof err === "object") {
          const text = NativeString(err.message || err);
          if (!err.code || err.code === "ERR_REQUIRE_ESM") {
            if (/while it is evaluating/.test(text) || /Cannot require\(\) ES Module .* in a cycle/i.test(text)) err.code = "ERR_REQUIRE_CYCLE";
            else if (/top-level await|ERR_REQUIRE_ASYNC_MODULE/i.test(text)) {
              err.code = "ERR_REQUIRE_ASYNC_MODULE";
            } else if (!err.code) err.code = "ERR_REQUIRE_ESM";
          }
        }
        throw err;
      } finally {
        ops.op_npm_cjs_finish_require_esm(capabilityToken);
      }
    },
    loadCjsSource(id) {
      const loaded = throwCoded(ops.op_npm_cjs_load(capabilityToken, id));
      if (!loaded || typeof loaded.source !== "string") {
        throw new NativeError("cjsHost.loadCjsSource must return a string");
      }
      return loaded.source;
    },
    npmFilePath(id) {
      return ops.op_node_url_file_to_path(id);
    },
    canCreateRequire(filename) {
      // Caller comes from the native V8 stack inside the op, not this argument.
      return ops.op_npm_cjs_can_create_require(capabilityToken, filename);
    },
    evalFunctionWithFilename(params, body, filename) {
      // Compile-only (never executes) under the module origin; see
      // `op_npm_cjs_eval_function`.
      return ops.op_npm_cjs_eval_function(capabilityToken, params, body, filename);
    },
    evictAuthorized(id) {
      ops.op_npm_cjs_evict_authorized(capabilityToken, id);
    },
    isTrustedLocalCaller() {
      return ops.op_npm_cjs_is_trusted_local_caller(capabilityToken).allowed === true;
    },
    allowFacade(url) {
      return ops.op_npm_cjs_allow_facade(capabilityToken, url);
    },
    intrinsics: intrinsicsArg ?? null,
  }, getBuiltin);
  objectDefineProperty(runtime, "getBuiltinModule", { __proto__: null, value: getBuiltin, writable: true, enumerable: true, configurable: true });
  return runtime;
}
