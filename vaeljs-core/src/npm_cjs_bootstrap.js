function __vaelSnapCjsBootstrap(capabilityToken) {
  const root = globalThis.__vaelNativeNodeModules;
  const processMod = root["node:process"];
  const ops = Deno.core.ops;
  // Capture the native builtin lookup once, before user code. The factory and
  // `runtime.getBuiltinModule` must not re-read `process.getBuiltinModule` on
  // every call: a guest mutation could otherwise authorize a non-builtin for
  // the root require() or substitute a value another caller sees.
  const builtinLookup = processMod.getBuiltinModule;
  const reflectApply = Reflect.apply;
  const getBuiltin = (id) => reflectApply(builtinLookup, processMod, [id]);
  // Captured before deletion. User and npm code must not be able to call
  // `Deno.core.ops.op_import_sync("vael:fs")` or `op_import_sync_with_source`.
  const opImportSync = ops.op_import_sync;
  for (const name of ["op_import_sync", "op_import_sync_with_source"]) {
    if (name in ops) {
      if (delete ops[name] !== true || typeof ops[name] !== "undefined" || name in ops) {
        throw new Error(`cannot delete Deno.core.ops.${name}`);
      }
    }
  }
  const factory = __FACTORY__;
  function throwCoded(result) {
    if (result && result.error === true) {
      const err = new Error(result.message || "cjs host error");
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
          const text = String(err.message || err);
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
        throw new Error("cjsHost.loadCjsSource must return a string");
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
  }, getBuiltin);
  runtime.getBuiltinModule = getBuiltin;
  return runtime;
}