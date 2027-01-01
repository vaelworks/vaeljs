/*
 * vaeljs.napi — Real C11 Node-API (N-API v1) Runtime backed by QuickJS-NG.
 *
 * Exports the public `napi_*` C ABI symbols with default visibility so real
 * dynamically loaded `.node` native addons resolve against them at load time,
 * plus the `vael_napi_*` host bridge consumed by `pkgs/napi/src/napi.blood`.
 */

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#ifndef _WIN32
#include <stdatomic.h>
#include <time.h>
#endif

#ifdef _WIN32
#include <windows.h>
#define VAEL_NAPI_EXPORT __declspec(dllexport)
typedef DWORD vael_thread_id;
typedef HANDLE vael_thread_t;
typedef CRITICAL_SECTION vael_mutex_t;
typedef CONDITION_VARIABLE vael_cond_t;
#define vael_current_thread() GetCurrentThreadId()
#define vael_same_thread(a, b) ((a) == (b))
#define vael_mutex_init(m) InitializeCriticalSection(m)
#define vael_mutex_destroy(m) DeleteCriticalSection(m)
#define vael_mutex_lock(m) EnterCriticalSection(m)
#define vael_mutex_unlock(m) LeaveCriticalSection(m)
#define vael_cond_init(c) InitializeConditionVariable(c)
#define vael_cond_destroy(c) ((void)(c))
#define vael_cond_signal(c) WakeConditionVariable(c)
#define vael_cond_broadcast(c) WakeAllConditionVariable(c)
#define vael_cond_wait(c, m) SleepConditionVariableCS((c), (m), INFINITE)
static inline int vael_cond_timedwait_ms(CONDITION_VARIABLE *c, CRITICAL_SECTION *m, int64_t timeout_ms) {
    BOOL ok = SleepConditionVariableCS(c, m, timeout_ms > 0 ? (DWORD)timeout_ms : 0);
    return ok ? 0 : 1;
}
static inline int64_t vael_now_ms(void) { return (int64_t)GetTickCount64(); }
#else
#include <dlfcn.h>
#include <errno.h>
#include <pthread.h>
#include <sys/stat.h>
#include <sys/types.h>
#include <sys/wait.h>
#include <unistd.h>
#define VAEL_NAPI_EXPORT __attribute__((visibility("default")))
typedef pthread_t vael_thread_id;
typedef pthread_t vael_thread_t;
typedef pthread_mutex_t vael_mutex_t;
typedef pthread_cond_t vael_cond_t;
#define vael_current_thread() pthread_self()
#define vael_same_thread(a, b) pthread_equal((a), (b))
#define vael_mutex_init(m) pthread_mutex_init((m), NULL)
#define vael_mutex_destroy(m) pthread_mutex_destroy(m)
#define vael_mutex_lock(m) pthread_mutex_lock(m)
#define vael_mutex_unlock(m) pthread_mutex_unlock(m)
#define vael_cond_init(c) pthread_cond_init((c), NULL)
#define vael_cond_destroy(c) pthread_cond_destroy(c)
#define vael_cond_signal(c) pthread_cond_signal(c)
#define vael_cond_broadcast(c) pthread_cond_broadcast(c)
#define vael_cond_wait(c, m) pthread_cond_wait((c), (m))
static inline int vael_cond_timedwait_ms(pthread_cond_t *c, pthread_mutex_t *m, int64_t timeout_ms) {
    struct timespec ts;
    clock_gettime(CLOCK_REALTIME, &ts);
    ts.tv_sec += (time_t)(timeout_ms / 1000);
    ts.tv_nsec += (long)((timeout_ms % 1000) * 1000000L);
    if (ts.tv_nsec >= 1000000000L) { ts.tv_sec += 1; ts.tv_nsec -= 1000000000L; }
    int rc = pthread_cond_timedwait(c, m, &ts);
    return rc == ETIMEDOUT ? 1 : rc;
}
static inline int64_t vael_now_ms(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (int64_t)ts.tv_sec * 1000 + ts.tv_nsec / 1000000;
}
#endif

#include "quickjs.h"

/* ========================================================================= */
/* Public N-API v1 ABI types & constants                                     */
/* ========================================================================= */

#define VAEL_NAPI_ABI_VERSION 1u
#define VAEL_NAPI_MAX_CONCURRENT_ASYNC_THREADS 64u
#define VAEL_NAPI_ENV_FREE_DRAIN_TIMEOUT_MS 5000
#define NAPI_AUTO_LENGTH ((size_t)-1)

typedef enum {
    napi_ok = 0,
    napi_invalid_arg = 1,
    napi_object_expected = 2,
    napi_string_expected = 3,
    napi_name_expected = 4,
    napi_function_expected = 5,
    napi_number_expected = 6,
    napi_boolean_expected = 7,
    napi_array_expected = 8,
    napi_generic_failure = 9,
    napi_pending_exception = 10,
    napi_cancelled = 11,
    napi_escape_called_twice = 12,
    napi_handle_scope_mismatch = 13,
    napi_callback_scope_mismatch = 14,
    napi_queue_full = 15,
    napi_closing = 16,
    napi_bigint_expected = 17,
    napi_date_expected = 18,
    napi_arraybuffer_expected = 19,
    napi_detachable_arraybuffer_expected = 20,
    napi_would_deadlock = 21,
    napi_no_external_buffers_allowed = 22,
    napi_cannot_run_js = 23,
} napi_status;

typedef enum {
    napi_undefined = 0,
    napi_null = 1,
    napi_boolean = 2,
    napi_number = 3,
    napi_string = 4,
    napi_symbol = 5,
    napi_object = 6,
    napi_function = 7,
    napi_external = 8,
    napi_bigint = 9,
} napi_valuetype;

typedef enum {
    napi_default = 0,
    napi_writable = 1 << 0,
    napi_enumerable = 1 << 1,
    napi_configurable = 1 << 2,
    napi_static = 1 << 10,
    napi_default_method = napi_writable | napi_configurable,
    napi_default_jsproperty = napi_writable | napi_enumerable | napi_configurable,
} napi_property_attributes;

typedef enum {
    napi_tsfn_nonblocking = 0,
    napi_tsfn_blocking = 1,
} napi_threadsafe_function_call_mode;

typedef enum {
    napi_tsfn_release = 0,
    napi_tsfn_abort = 1,
} napi_threadsafe_function_release_mode;

typedef struct napi_env__ *napi_env;
typedef struct napi_value__ *napi_value;
typedef struct napi_ref__ *napi_ref;
typedef struct napi_handle_scope__ *napi_handle_scope;
typedef struct napi_escapable_handle_scope__ *napi_escapable_handle_scope;
typedef struct napi_callback_info__ *napi_callback_info;
typedef struct napi_deferred__ *napi_deferred;
typedef struct napi_async_work__ *napi_async_work;
typedef struct napi_threadsafe_function__ *napi_threadsafe_function;

typedef struct {
    const char *error_message;
    void *engine_reserved;
    uint32_t engine_error_code;
    int32_t error_code;
} napi_extended_error_info;

typedef struct {
    uint32_t major;
    uint32_t minor;
    uint32_t patch;
    const char *release;
} napi_node_version;

typedef napi_value (*napi_callback)(napi_env env, napi_callback_info info);
typedef void (*napi_finalize)(napi_env env, void *finalize_data, void *finalize_hint);
typedef void (*napi_async_execute_callback)(napi_env env, void *data);
typedef void (*napi_async_complete_callback)(napi_env env, napi_status status, void *data);
typedef void (*napi_threadsafe_function_call_js)(napi_env env, napi_value js_callback,
                                                 void *context, void *data);

typedef struct {
    const char *utf8name;
    napi_value name;
    napi_callback method;
    napi_callback getter;
    napi_callback setter;
    napi_value value;
    int attributes;
    void *data;
} napi_property_descriptor;

typedef struct {
    int nm_version;
    unsigned int nm_flags;
    const char *nm_filename;
    napi_value (*nm_register_func)(napi_env env, napi_value exports);
    const char *nm_modname;
    void *nm_priv;
    void *reserved[4];
} napi_module;

/* ========================================================================= */
/* Internal runtime structures                                               */
/* ========================================================================= */

struct napi_value__ {
    JSValue val;
};

struct napi_handle_scope__ {
    struct napi_handle_scope__ *parent;
    struct napi_value__ **handles;
    size_t count;
    size_t cap;
    bool is_escapable;
    bool escaped;
    bool is_internal;
};

struct napi_escapable_handle_scope__ {
    struct napi_handle_scope__ base;
};

struct napi_callback_info__ {
    JSValueConst receiver;
    JSValueConst new_target;
    int argc;
    JSValueConst *argv;
    void *data;
};

struct napi_deferred__ {
    napi_env env;
    JSValue resolve_fn;
    JSValue reject_fn;
};

typedef struct NapiWeakTracker {
    struct napi_ref__ *refs_head;
} NapiWeakTracker;

struct napi_ref__ {
    napi_env env;
    JSValue val;
    JSValue weak_val;
    bool is_object;
    bool alive;
    uint32_t refcount;
    NapiWeakTracker *tracker;
    struct napi_ref__ *tracker_prev;
    struct napi_ref__ *tracker_next;
    struct napi_ref__ *prev;
    struct napi_ref__ *next;
};

typedef struct NapiFnData {
    napi_env env;
    napi_callback cb;
    void *data;
    bool is_class;
} NapiFnData;

typedef struct NapiExternalData {
    napi_env env;
    void *data;
    napi_finalize finalize;
    void *hint;
} NapiExternalData;

typedef struct NapiWrapData {
    napi_env env;
    void *data;
    napi_finalize finalize;
    void *hint;
    bool detached;
} NapiWrapData;

typedef struct NapiExtBufData {
    napi_env env;
    void *orig_data;
    napi_finalize finalize;
    void *hint;
    bool free_with_libc;
    bool uses_sentinel;
} NapiExtBufData;

static uint8_t g_empty_buf_sentinel = 0;

typedef struct NapiCleanupHook {
    void (*hook)(void *);
    void *arg;
    struct NapiCleanupHook *next;
} NapiCleanupHook;

typedef struct NapiLoadedAddon {
    char *path;
    void *dl_handle;
    JSValue exports;
    struct NapiLoadedAddon *next;
} NapiLoadedAddon;

struct napi_async_work__ {
    napi_env env;
    napi_async_execute_callback execute;
    napi_async_complete_callback complete;
    void *data;
    int state; /* 0=idle, 1=queued, 2=completed, 3=done, 4=cancelled */
    vael_thread_t worker;
    bool thread_started;
    struct napi_async_work__ *next_completed;
};

typedef struct TsfnItem {
    void *data;
    struct TsfnItem *next;
} TsfnItem;

struct napi_threadsafe_function__ {
    napi_env env;
    JSValue js_fn;
    size_t max_queue_size;
    size_t thread_count;
    void *finalize_data;
    napi_finalize finalize_cb;
    void *context;
    napi_threadsafe_function_call_js call_js_cb;
    bool closing;
    bool aborted;
    bool finalized;
    bool refed;
    size_t aborting;
    TsfnItem *head;
    TsfnItem *tail;
    size_t queue_len;
    struct napi_threadsafe_function__ *next;
};

struct napi_env__ {
    JSRuntime *rt;
    JSContext *ctx;
    vael_thread_id owner_thread;

    JSClassID fn_class_id;
    JSClassID external_class_id;
    JSClassID wrap_holder_class_id;
    JSClassID weak_tracker_class_id;

    JSValue wrap_sym;
    JSAtom wrap_atom;
    JSValue buffer_sym;
    JSAtom buffer_atom;
    JSValue weak_sym;
    JSAtom weak_atom;

    struct napi_handle_scope__ *top_scope;

    bool has_pending_exception;
    JSValue pending_exception;
    napi_extended_error_info last_error;

    void *instance_data;
    napi_finalize instance_finalize;
    void *instance_hint;
    bool has_instance_data;

    NapiCleanupHook *cleanup_hooks;
    NapiLoadedAddon *addons;
    struct napi_ref__ *refs;

    vael_mutex_t mutex;
    vael_cond_t cond;
    size_t active_async_works;
    struct napi_async_work__ *completed_works_head;
    struct napi_async_work__ *completed_works_tail;

    struct napi_threadsafe_function__ *tsfns;
    size_t active_refed_tsfns;
    bool shutting_down;
};

static const napi_node_version g_node_version = {
    22, 0, 0, "vaeljs"
};

/* Thread-local slot for __attribute__((constructor)) / DllMain napi_module_register */
#if defined(_MSC_VER)
static __declspec(thread) napi_module *tls_pending_module = NULL;
#else
static _Thread_local napi_module *tls_pending_module = NULL;
#endif

/* ========================================================================= */
/* Internal helpers                                                          */
/* ========================================================================= */

static bool is_owner_thread(napi_env env) {
    return env != NULL && vael_same_thread(env->owner_thread, vael_current_thread());
}

static napi_status set_last_error(napi_env env, napi_status code, const char *msg) {
    if (env) {
        env->last_error.error_code = (int32_t)code;
        env->last_error.error_message = msg ? msg : "unknown error";
        env->last_error.engine_reserved = NULL;
        env->last_error.engine_error_code = 0;
    }
    return code;
}

static napi_status check_env(napi_env env) {
    if (!env) return napi_invalid_arg;
    if (!is_owner_thread(env)) return napi_cannot_run_js;
    return napi_ok;
}

static napi_status clear_ok(napi_env env) {
    return set_last_error(env, napi_ok, "ok");
}

#define CHECK_ENV(env) do { \
    napi_status _st = check_env(env); \
    if (_st != napi_ok) return _st; \
} while (0)

#define CHECK_ARG(env, arg) do { \
    if (!(arg)) return set_last_error((env), napi_invalid_arg, "invalid argument"); \
} while (0)

static struct napi_handle_scope__ *push_scope_internal(napi_env env, bool is_escapable, bool is_internal) {
    struct napi_handle_scope__ *s = (struct napi_handle_scope__ *)calloc(1, sizeof(*s));
    if (!s) return NULL;
    s->parent = env->top_scope;
    s->is_escapable = is_escapable;
    s->is_internal = is_internal;
    env->top_scope = s;
    return s;
}

static void free_scope_handles(napi_env env, struct napi_handle_scope__ *s) {
    for (size_t i = 0; i < s->count; i++) {
        if (s->handles[i]) {
            JS_FreeValue(env->ctx, s->handles[i]->val);
            free(s->handles[i]);
        }
    }
    free(s->handles);
    s->handles = NULL;
    s->count = 0;
    s->cap = 0;
}

static void pop_scope_internal(napi_env env, struct napi_handle_scope__ *s) {
    if (!s) return;
    free_scope_handles(env, s);
    env->top_scope = s->parent;
    free(s);
}

static napi_value scope_add_value(napi_env env, struct napi_handle_scope__ *s, JSValue val) {
    if (!s) {
        JS_FreeValue(env->ctx, val);
        return NULL;
    }
    struct napi_value__ *h = (struct napi_value__ *)malloc(sizeof(*h));
    if (!h) {
        JS_FreeValue(env->ctx, val);
        return NULL;
    }
    h->val = val;
    if (s->count == s->cap) {
        size_t next_cap = s->cap == 0 ? 16 : s->cap * 2;
        struct napi_value__ **next = (struct napi_value__ **)realloc(
            s->handles, next_cap * sizeof(*next));
        if (!next) {
            JS_FreeValue(env->ctx, val);
            free(h);
            return NULL;
        }
        s->handles = next;
        s->cap = next_cap;
    }
    s->handles[s->count++] = h;
    return h;
}

static napi_value new_handle(napi_env env, JSValue val) {
    return scope_add_value(env, env->top_scope, val);
}

#define RETURN_HANDLE(env, jsval, out_ptr) do { \
    napi_value _vh = new_handle((env), (jsval)); \
    if (!_vh) return set_last_error((env), napi_generic_failure, "out of memory"); \
    *(out_ptr) = _vh; \
    return clear_ok((env)); \
} while (0)

static void capture_js_exception(napi_env env) {
    if (JS_HasException(env->ctx)) {
        if (env->has_pending_exception) {
            JS_FreeValue(env->ctx, env->pending_exception);
        }
        env->pending_exception = JS_GetException(env->ctx);
        env->has_pending_exception = true;
    }
}

static void set_pending_exception(napi_env env, JSValue exc) {
    if (env->has_pending_exception) {
        JS_FreeValue(env->ctx, env->pending_exception);
    }
    env->pending_exception = exc;
    env->has_pending_exception = true;
}

static void write_err_cstr(const char *msg, uint8_t *err_buf, size_t err_cap, size_t *err_len) {
    if (!msg) msg = "unknown N-API error";
    size_t n = strlen(msg);
    if (err_len) *err_len = n;
    if (err_buf && err_cap > 0) {
        size_t copy = n < err_cap ? n : err_cap;
        memcpy(err_buf, msg, copy);
    }
}

static void format_js_exception_to_buf(JSContext *ctx, JSValueConst exc,
                                       uint8_t *err_buf, size_t err_cap, size_t *err_len) {
    const char *s = JS_ToCString(ctx, exc);
    if (s) {
        write_err_cstr(s, err_buf, err_cap, err_len);
        JS_FreeCString(ctx, s);
    } else {
        write_err_cstr("JavaScript exception", err_buf, err_cap, err_len);
    }
}

/* ========================================================================= */
/* QuickJS custom class callbacks                                            */
/* ========================================================================= */

static void napi_fn_finalizer(JSRuntime *rt, JSValueConst val) {
    (void)rt;
    napi_env env = (napi_env)JS_GetRuntimeOpaque(rt);
    if (!env) return;
    NapiFnData *d = (NapiFnData *)JS_GetOpaque(val, env->fn_class_id);
    if (d) {
        free(d);
    }
}

static JSValue napi_fn_call(JSContext *ctx, JSValueConst func_obj,
                            JSValueConst this_val, int argc,
                            JSValueConst *argv, int flags) {
    napi_env env = (napi_env)JS_GetContextOpaque(ctx);
    if (!env) return JS_ThrowInternalError(ctx, "N-API env missing");
    NapiFnData *d = (NapiFnData *)JS_GetOpaque(func_obj, env->fn_class_id);
    if (!d || !d->cb) return JS_ThrowInternalError(ctx, "N-API function data missing");

    bool is_ctor = (flags & JS_CALL_FLAG_CONSTRUCTOR) != 0;
    JSValue inst = JS_UNDEFINED;
    JSValueConst receiver = this_val;
    JSValueConst new_target = JS_UNDEFINED;

    if (is_ctor) {
        new_target = this_val;
        JSValue proto = JS_GetPropertyStr(ctx, this_val, "prototype");
        if (JS_IsObject(proto)) {
            inst = JS_NewObjectProto(ctx, proto);
        } else {
            inst = JS_NewObject(ctx);
        }
        JS_FreeValue(ctx, proto);
        if (JS_IsException(inst)) return JS_EXCEPTION;
        receiver = inst;
    }

    struct napi_callback_info__ cb_info;
    cb_info.receiver = receiver;
    cb_info.new_target = new_target;
    cb_info.argc = argc;
    cb_info.argv = argv;
    cb_info.data = d->data;

    struct napi_handle_scope__ *scope = push_scope_internal(env, false, true);
    napi_value ret_handle = d->cb(env, &cb_info);

    JSValue ret_val = JS_UNDEFINED;
    bool has_exc = env->has_pending_exception || JS_HasException(ctx);
    if (!has_exc && ret_handle != NULL) {
        ret_val = JS_DupValue(ctx, ret_handle->val);
    }

    pop_scope_internal(env, scope);

    if (env->has_pending_exception) {
        JSValue exc = env->pending_exception;
        env->pending_exception = JS_UNDEFINED;
        env->has_pending_exception = false;
        if (is_ctor) JS_FreeValue(ctx, inst);
        JS_FreeValue(ctx, ret_val);
        return JS_Throw(ctx, exc);
    }
    if (JS_HasException(ctx)) {
        if (is_ctor) JS_FreeValue(ctx, inst);
        JS_FreeValue(ctx, ret_val);
        return JS_EXCEPTION;
    }

    if (is_ctor) {
        if (JS_IsObject(ret_val) || JS_IsFunction(ctx, ret_val)) {
            JS_FreeValue(ctx, inst);
            return ret_val;
        }
        JS_FreeValue(ctx, ret_val);
        return inst;
    }

    return ret_val;
}

static void napi_external_finalizer(JSRuntime *rt, JSValueConst val) {
    napi_env env = (napi_env)JS_GetRuntimeOpaque(rt);
    if (!env) return;
    NapiExternalData *d = (NapiExternalData *)JS_GetOpaque(val, env->external_class_id);
    if (d) {
        if (d->finalize) {
            d->finalize(d->env, d->data, d->hint);
        }
        free(d);
    }
}

static void napi_wrap_holder_finalizer(JSRuntime *rt, JSValueConst val) {
    napi_env env = (napi_env)JS_GetRuntimeOpaque(rt);
    if (!env) return;
    NapiWrapData *d = (NapiWrapData *)JS_GetOpaque(val, env->wrap_holder_class_id);
    if (d) {
        if (!d->detached && d->finalize) {
            d->finalize(d->env, d->data, d->hint);
        }
        free(d);
    }
}

static void napi_weak_tracker_finalizer(JSRuntime *rt, JSValueConst val) {
    napi_env env = (napi_env)JS_GetRuntimeOpaque(rt);
    if (!env) return;
    NapiWeakTracker *tr = (NapiWeakTracker *)JS_GetOpaque(val, env->weak_tracker_class_id);
    if (tr) {
        struct napi_ref__ *r = tr->refs_head;
        while (r) {
            struct napi_ref__ *next = r->tracker_next;
            r->alive = false;
            r->weak_val = JS_UNDEFINED;
            r->tracker = NULL;
            r->tracker_prev = NULL;
            r->tracker_next = NULL;
            r = next;
        }
        free(tr);
    }
}

static void *napi_ext_buf_realloc(JSRuntime *rt, void *opaque, void *ptr, size_t size) {
    (void)rt;
    NapiExtBufData *d = (NapiExtBufData *)opaque;
    if (size == 0) {
        if (d) {
            if (d->finalize) {
                d->finalize(d->env, d->orig_data, d->hint);
            } else if (d->free_with_libc && !d->uses_sentinel) {
                free(ptr);
            }
            free(d);
        }
        return NULL;
    }
    return NULL;
}

static JSValue js_buffer_is_buffer(JSContext *ctx, JSValueConst this_val,
                                   int argc, JSValueConst *argv) {
    (void)this_val;
    if (argc < 1 || !JS_IsObject(argv[0])) return JS_FALSE;
    napi_env env = (napi_env)JS_GetContextOpaque(ctx);
    if (!env) return JS_FALSE;
    int has = JS_HasProperty(ctx, argv[0], env->buffer_atom);
    return JS_NewBool(ctx, has == 1);
}

/* ========================================================================= */
/* Public N-API C functions                                                  */
/* ========================================================================= */

VAEL_NAPI_EXPORT void napi_module_register(napi_module *mod) {
    tls_pending_module = mod;
}

/* --- Handle Scopes --- */

VAEL_NAPI_EXPORT napi_status napi_open_handle_scope(napi_env env, napi_handle_scope *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, result);
    struct napi_handle_scope__ *s = push_scope_internal(env, false, false);
    if (!s) return set_last_error(env, napi_generic_failure, "out of memory");
    *result = s;
    return clear_ok(env);
}

VAEL_NAPI_EXPORT napi_status napi_close_handle_scope(napi_env env, napi_handle_scope scope) {
    CHECK_ENV(env);
    CHECK_ARG(env, scope);
    if (env->top_scope != scope || scope->is_escapable || scope->is_internal) {
        return set_last_error(env, napi_handle_scope_mismatch, "handle scope mismatch");
    }
    pop_scope_internal(env, scope);
    return clear_ok(env);
}

VAEL_NAPI_EXPORT napi_status napi_open_escapable_handle_scope(
    napi_env env, napi_escapable_handle_scope *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, result);
    struct napi_handle_scope__ *s = push_scope_internal(env, true, false);
    if (!s) return set_last_error(env, napi_generic_failure, "out of memory");
    *result = (napi_escapable_handle_scope)s;
    return clear_ok(env);
}

VAEL_NAPI_EXPORT napi_status napi_close_escapable_handle_scope(
    napi_env env, napi_escapable_handle_scope scope) {
    CHECK_ENV(env);
    CHECK_ARG(env, scope);
    struct napi_handle_scope__ *s = (struct napi_handle_scope__ *)scope;
    if (env->top_scope != s || !s->is_escapable || s->is_internal) {
        return set_last_error(env, napi_handle_scope_mismatch, "escapable handle scope mismatch");
    }
    pop_scope_internal(env, s);
    return clear_ok(env);
}

VAEL_NAPI_EXPORT napi_status napi_escape_handle(
    napi_env env, napi_escapable_handle_scope scope,
    napi_value escapee, napi_value *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, scope);
    CHECK_ARG(env, escapee);
    CHECK_ARG(env, result);
    struct napi_handle_scope__ *s = (struct napi_handle_scope__ *)scope;
    if (env->top_scope != s || !s->is_escapable || !s->parent) {
        return set_last_error(env, napi_handle_scope_mismatch, "escapable handle scope mismatch");
    }
    if (s->escaped) {
        return set_last_error(env, napi_escape_called_twice, "escape handle already called");
    }
    napi_value out = scope_add_value(env, s->parent, JS_DupValue(env->ctx, escapee->val));
    if (!out) return set_last_error(env, napi_generic_failure, "out of memory");
    s->escaped = true;
    *result = out;
    return clear_ok(env);
}

/* --- Values & Primitives --- */

VAEL_NAPI_EXPORT napi_status napi_get_undefined(napi_env env, napi_value *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, result);
    RETURN_HANDLE(env, JS_UNDEFINED, result);
}

VAEL_NAPI_EXPORT napi_status napi_get_null(napi_env env, napi_value *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, result);
    RETURN_HANDLE(env, JS_NULL, result);
}

VAEL_NAPI_EXPORT napi_status napi_get_boolean(napi_env env, bool value, napi_value *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, result);
    RETURN_HANDLE(env, JS_NewBool(env->ctx, value), result);
}

VAEL_NAPI_EXPORT napi_status napi_get_global(napi_env env, napi_value *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, result);
    RETURN_HANDLE(env, JS_GetGlobalObject(env->ctx), result);
}

VAEL_NAPI_EXPORT napi_status napi_create_int32(napi_env env, int32_t value, napi_value *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, result);
    RETURN_HANDLE(env, JS_NewInt32(env->ctx, value), result);
}

VAEL_NAPI_EXPORT napi_status napi_create_uint32(napi_env env, uint32_t value, napi_value *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, result);
    RETURN_HANDLE(env, JS_NewUint32(env->ctx, value), result);
}

VAEL_NAPI_EXPORT napi_status napi_create_int64(napi_env env, int64_t value, napi_value *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, result);
    RETURN_HANDLE(env, JS_NewInt64(env->ctx, value), result);
}

VAEL_NAPI_EXPORT napi_status napi_create_double(napi_env env, double value, napi_value *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, result);
    RETURN_HANDLE(env, JS_NewFloat64(env->ctx, value), result);
}

VAEL_NAPI_EXPORT napi_status napi_create_string_utf8(
    napi_env env, const char *str, size_t length, napi_value *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, result);
    if (!str && length != 0 && length != NAPI_AUTO_LENGTH) {
        return set_last_error(env, napi_invalid_arg, "null string pointer");
    }
    size_t len = (length == NAPI_AUTO_LENGTH) ? (str ? strlen(str) : 0) : length;
    JSValue v = JS_NewStringLen(env->ctx, str ? str : "", len);
    if (JS_IsException(v)) {
        capture_js_exception(env);
        return set_last_error(env, napi_pending_exception, "failed to create string");
    }
    RETURN_HANDLE(env, v, result);
}

VAEL_NAPI_EXPORT napi_status napi_create_string_utf16(
    napi_env env, const uint16_t *str, size_t length, napi_value *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, result);
    if (!str && length != 0 && length != NAPI_AUTO_LENGTH) {
        return set_last_error(env, napi_invalid_arg, "null utf16 string pointer");
    }
    size_t len = 0;
    if (length == NAPI_AUTO_LENGTH) {
        if (str) {
            while (str[len] != 0) len++;
        }
    } else {
        len = length;
    }
    static const uint16_t empty_u16 = 0;
    JSValue v = JS_NewStringUTF16(env->ctx, str ? str : &empty_u16, len);
    if (JS_IsException(v)) {
        capture_js_exception(env);
        return set_last_error(env, napi_pending_exception, "failed to create utf16 string");
    }
    RETURN_HANDLE(env, v, result);
}

VAEL_NAPI_EXPORT napi_status napi_create_string_latin1(
    napi_env env, const char *str, size_t length, napi_value *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, result);
    if (!str && length != 0 && length != NAPI_AUTO_LENGTH) {
        return set_last_error(env, napi_invalid_arg, "null latin1 string pointer");
    }
    size_t len = (length == NAPI_AUTO_LENGTH) ? (str ? strlen(str) : 0) : length;
    uint16_t *u16 = (uint16_t *)malloc((len + 1) * sizeof(uint16_t));
    if (!u16) return set_last_error(env, napi_generic_failure, "out of memory");
    for (size_t i = 0; i < len; i++) {
        u16[i] = (uint8_t)str[i];
    }
    u16[len] = 0;
    JSValue v = JS_NewStringUTF16(env->ctx, u16, len);
    free(u16);
    if (JS_IsException(v)) {
        capture_js_exception(env);
        return set_last_error(env, napi_pending_exception, "failed to create latin1 string");
    }
    RETURN_HANDLE(env, v, result);
}

VAEL_NAPI_EXPORT napi_status napi_create_symbol(
    napi_env env, napi_value description, napi_value *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, result);
    const char *desc_cstr = NULL;
    if (description != NULL && !JS_IsUndefined(description->val)) {
        if (!JS_IsString(description->val)) {
            return set_last_error(env, napi_string_expected, "symbol description must be a string");
        }
        desc_cstr = JS_ToCString(env->ctx, description->val);
        if (!desc_cstr) {
            capture_js_exception(env);
            return set_last_error(env, napi_pending_exception, "failed to read symbol description");
        }
    }
    JSValue sym = JS_NewSymbol(env->ctx, desc_cstr, false);
    if (desc_cstr) JS_FreeCString(env->ctx, desc_cstr);
    if (JS_IsException(sym)) {
        capture_js_exception(env);
        return set_last_error(env, napi_pending_exception, "failed to create symbol");
    }
    RETURN_HANDLE(env, sym, result);
}

VAEL_NAPI_EXPORT napi_status napi_create_external(
    napi_env env, void *data, napi_finalize finalize_cb, void *finalize_hint, napi_value *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, result);
    JSValue obj = JS_NewObjectClass(env->ctx, env->external_class_id);
    if (JS_IsException(obj)) {
        capture_js_exception(env);
        return set_last_error(env, napi_pending_exception, "failed to create external");
    }
    NapiExternalData *d = (NapiExternalData *)calloc(1, sizeof(*d));
    if (!d) {
        JS_FreeValue(env->ctx, obj);
        return set_last_error(env, napi_generic_failure, "out of memory");
    }
    d->env = env;
    d->data = data;
    d->finalize = finalize_cb;
    d->hint = finalize_hint;
    JS_SetOpaque(obj, d);
    RETURN_HANDLE(env, obj, result);
}

VAEL_NAPI_EXPORT napi_status napi_get_value_external(
    napi_env env, napi_value value, void **result) {
    CHECK_ENV(env);
    CHECK_ARG(env, value);
    CHECK_ARG(env, result);
    if (JS_GetClassID(value->val) != env->external_class_id) {
        return set_last_error(env, napi_invalid_arg, "expected external value");
    }
    NapiExternalData *d = (NapiExternalData *)JS_GetOpaque(value->val, env->external_class_id);
    if (!d) return set_last_error(env, napi_invalid_arg, "missing external data");
    *result = d->data;
    return clear_ok(env);
}

VAEL_NAPI_EXPORT napi_status napi_get_value_int32(
    napi_env env, napi_value value, int32_t *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, value);
    CHECK_ARG(env, result);
    if (!JS_IsNumber(value->val)) {
        return set_last_error(env, napi_number_expected, "number expected");
    }
    int32_t v = 0;
    if (JS_ToInt32(env->ctx, &v, value->val) < 0) {
        capture_js_exception(env);
        return set_last_error(env, napi_pending_exception, "int32 conversion failed");
    }
    *result = v;
    return clear_ok(env);
}

VAEL_NAPI_EXPORT napi_status napi_get_value_uint32(
    napi_env env, napi_value value, uint32_t *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, value);
    CHECK_ARG(env, result);
    if (!JS_IsNumber(value->val)) {
        return set_last_error(env, napi_number_expected, "number expected");
    }
    uint32_t v = 0;
    if (JS_ToUint32(env->ctx, &v, value->val) < 0) {
        capture_js_exception(env);
        return set_last_error(env, napi_pending_exception, "uint32 conversion failed");
    }
    *result = v;
    return clear_ok(env);
}

VAEL_NAPI_EXPORT napi_status napi_get_value_int64(
    napi_env env, napi_value value, int64_t *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, value);
    CHECK_ARG(env, result);
    if (!JS_IsNumber(value->val)) {
        return set_last_error(env, napi_number_expected, "number expected");
    }
    if (JS_VALUE_GET_TAG(value->val) == JS_TAG_INT) {
        *result = (int64_t)JS_VALUE_GET_INT(value->val);
        return clear_ok(env);
    }
    double d = 0.0;
    if (JS_ToFloat64(env->ctx, &d, value->val) < 0) {
        capture_js_exception(env);
        return set_last_error(env, napi_pending_exception, "int64 conversion failed");
    }
    if (d != d || d >= 9223372036854775808.0 || d < -9223372036854775808.0) {
        *result = 0;
    } else {
        *result = (int64_t)d;
    }
    return clear_ok(env);
}

VAEL_NAPI_EXPORT napi_status napi_get_value_double(
    napi_env env, napi_value value, double *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, value);
    CHECK_ARG(env, result);
    if (!JS_IsNumber(value->val)) {
        return set_last_error(env, napi_number_expected, "number expected");
    }
    double d = 0.0;
    if (JS_ToFloat64(env->ctx, &d, value->val) < 0) {
        capture_js_exception(env);
        return set_last_error(env, napi_pending_exception, "double conversion failed");
    }
    *result = d;
    return clear_ok(env);
}

VAEL_NAPI_EXPORT napi_status napi_get_value_bool(
    napi_env env, napi_value value, bool *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, value);
    CHECK_ARG(env, result);
    if (!JS_IsBool(value->val)) {
        return set_last_error(env, napi_boolean_expected, "boolean expected");
    }
    *result = JS_VALUE_GET_BOOL(value->val);
    return clear_ok(env);
}

VAEL_NAPI_EXPORT napi_status napi_get_value_string_utf8(
    napi_env env, napi_value value, char *buf, size_t bufsize, size_t *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, value);
    if (!JS_IsString(value->val)) {
        return set_last_error(env, napi_string_expected, "string expected");
    }
    size_t len = 0;
    const char *s = JS_ToCStringLen(env->ctx, &len, value->val);
    if (!s) {
        capture_js_exception(env);
        return set_last_error(env, napi_pending_exception, "failed to read utf8 string");
    }
    if (!buf) {
        if (result) *result = len;
    } else if (bufsize > 0) {
        size_t copy = len < (bufsize - 1) ? len : (bufsize - 1);
        /* Avoid splitting a multi-byte UTF-8 sequence */
        while (copy > 0 && copy < len && (((unsigned char)s[copy] & 0xC0u) == 0x80u)) {
            copy--;
        }
        if (copy > 0) memcpy(buf, s, copy);
        buf[copy] = '\0';
        if (result) *result = copy;
    } else {
        if (result) *result = 0;
    }
    JS_FreeCString(env->ctx, s);
    return clear_ok(env);
}

VAEL_NAPI_EXPORT napi_status napi_get_value_string_utf16(
    napi_env env, napi_value value, uint16_t *buf, size_t bufsize, size_t *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, value);
    if (!JS_IsString(value->val)) {
        return set_last_error(env, napi_string_expected, "string expected");
    }
    size_t len = 0;
    const uint16_t *u = JS_ToCStringLenUTF16(env->ctx, &len, value->val);
    if (!u) {
        capture_js_exception(env);
        return set_last_error(env, napi_pending_exception, "failed to read utf16 string");
    }
    if (!buf) {
        if (result) *result = len;
    } else if (bufsize > 0) {
        size_t copy = len < (bufsize - 1) ? len : (bufsize - 1);
        if (copy > 0) memcpy(buf, u, copy * sizeof(uint16_t));
        buf[copy] = 0;
        if (result) *result = copy;
    } else {
        if (result) *result = 0;
    }
    JS_FreeCStringUTF16(env->ctx, u);
    return clear_ok(env);
}

VAEL_NAPI_EXPORT napi_status napi_typeof(
    napi_env env, napi_value value, napi_valuetype *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, value);
    CHECK_ARG(env, result);
    JSValueConst v = value->val;
    if (JS_IsUndefined(v)) *result = napi_undefined;
    else if (JS_IsNull(v)) *result = napi_null;
    else if (JS_IsBool(v)) *result = napi_boolean;
    else if (JS_IsNumber(v)) *result = napi_number;
    else if (JS_IsString(v)) *result = napi_string;
    else if (JS_IsSymbol(v)) *result = napi_symbol;
    else if (JS_IsBigInt(v)) *result = napi_bigint;
    else if (JS_GetClassID(v) == env->external_class_id) *result = napi_external;
    else if (JS_IsFunction(env->ctx, v)) *result = napi_function;
    else *result = napi_object;
    return clear_ok(env);
}

VAEL_NAPI_EXPORT napi_status napi_strict_equals(
    napi_env env, napi_value lhs, napi_value rhs, bool *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, lhs);
    CHECK_ARG(env, rhs);
    CHECK_ARG(env, result);
    *result = JS_IsStrictEqual(env->ctx, lhs->val, rhs->val);
    return clear_ok(env);
}

/* --- Objects & Arrays --- */

VAEL_NAPI_EXPORT napi_status napi_create_object(napi_env env, napi_value *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, result);
    JSValue obj = JS_NewObject(env->ctx);
    if (JS_IsException(obj)) {
        capture_js_exception(env);
        return set_last_error(env, napi_pending_exception, "failed to create object");
    }
    RETURN_HANDLE(env, obj, result);
}

VAEL_NAPI_EXPORT napi_status napi_set_named_property(
    napi_env env, napi_value object, const char *utf8name, napi_value value) {
    CHECK_ENV(env);
    CHECK_ARG(env, object);
    CHECK_ARG(env, utf8name);
    CHECK_ARG(env, value);
    if (!JS_IsObject(object->val)) {
        return set_last_error(env, napi_object_expected, "object expected");
    }
    int rc = JS_SetPropertyStr(env->ctx, object->val, utf8name, JS_DupValue(env->ctx, value->val));
    if (rc < 0) {
        capture_js_exception(env);
        return set_last_error(env, napi_pending_exception, "set named property failed");
    }
    return clear_ok(env);
}

VAEL_NAPI_EXPORT napi_status napi_get_named_property(
    napi_env env, napi_value object, const char *utf8name, napi_value *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, object);
    CHECK_ARG(env, utf8name);
    CHECK_ARG(env, result);
    if (!JS_IsObject(object->val)) {
        return set_last_error(env, napi_object_expected, "object expected");
    }
    JSValue v = JS_GetPropertyStr(env->ctx, object->val, utf8name);
    if (JS_IsException(v)) {
        capture_js_exception(env);
        return set_last_error(env, napi_pending_exception, "get named property failed");
    }
    RETURN_HANDLE(env, v, result);
}

VAEL_NAPI_EXPORT napi_status napi_has_named_property(
    napi_env env, napi_value object, const char *utf8name, bool *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, object);
    CHECK_ARG(env, utf8name);
    CHECK_ARG(env, result);
    if (!JS_IsObject(object->val)) {
        return set_last_error(env, napi_object_expected, "object expected");
    }
    JSAtom atom = JS_NewAtom(env->ctx, utf8name);
    int rc = JS_HasProperty(env->ctx, object->val, atom);
    JS_FreeAtom(env->ctx, atom);
    if (rc < 0) {
        capture_js_exception(env);
        return set_last_error(env, napi_pending_exception, "has named property failed");
    }
    *result = (rc != 0);
    return clear_ok(env);
}

VAEL_NAPI_EXPORT napi_status napi_set_property(
    napi_env env, napi_value object, napi_value key, napi_value value) {
    CHECK_ENV(env);
    CHECK_ARG(env, object);
    CHECK_ARG(env, key);
    CHECK_ARG(env, value);
    if (!JS_IsObject(object->val)) {
        return set_last_error(env, napi_object_expected, "object expected");
    }
    JSAtom atom = JS_ValueToAtom(env->ctx, key->val);
    if (atom == JS_ATOM_NULL) {
        capture_js_exception(env);
        return set_last_error(env, napi_pending_exception, "invalid property key");
    }
    int rc = JS_SetProperty(env->ctx, object->val, atom, JS_DupValue(env->ctx, value->val));
    JS_FreeAtom(env->ctx, atom);
    if (rc < 0) {
        capture_js_exception(env);
        return set_last_error(env, napi_pending_exception, "set property failed");
    }
    return clear_ok(env);
}

VAEL_NAPI_EXPORT napi_status napi_get_property(
    napi_env env, napi_value object, napi_value key, napi_value *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, object);
    CHECK_ARG(env, key);
    CHECK_ARG(env, result);
    if (!JS_IsObject(object->val)) {
        return set_last_error(env, napi_object_expected, "object expected");
    }
    JSAtom atom = JS_ValueToAtom(env->ctx, key->val);
    if (atom == JS_ATOM_NULL) {
        capture_js_exception(env);
        return set_last_error(env, napi_pending_exception, "invalid property key");
    }
    JSValue v = JS_GetProperty(env->ctx, object->val, atom);
    JS_FreeAtom(env->ctx, atom);
    if (JS_IsException(v)) {
        capture_js_exception(env);
        return set_last_error(env, napi_pending_exception, "get property failed");
    }
    RETURN_HANDLE(env, v, result);
}

VAEL_NAPI_EXPORT napi_status napi_has_property(
    napi_env env, napi_value object, napi_value key, bool *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, object);
    CHECK_ARG(env, key);
    CHECK_ARG(env, result);
    if (!JS_IsObject(object->val)) {
        return set_last_error(env, napi_object_expected, "object expected");
    }
    JSAtom atom = JS_ValueToAtom(env->ctx, key->val);
    if (atom == JS_ATOM_NULL) {
        capture_js_exception(env);
        return set_last_error(env, napi_pending_exception, "invalid property key");
    }
    int rc = JS_HasProperty(env->ctx, object->val, atom);
    JS_FreeAtom(env->ctx, atom);
    if (rc < 0) {
        capture_js_exception(env);
        return set_last_error(env, napi_pending_exception, "has property failed");
    }
    *result = (rc != 0);
    return clear_ok(env);
}

VAEL_NAPI_EXPORT napi_status napi_delete_property(
    napi_env env, napi_value object, napi_value key, bool *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, object);
    CHECK_ARG(env, key);
    if (!JS_IsObject(object->val)) {
        return set_last_error(env, napi_object_expected, "object expected");
    }
    JSAtom atom = JS_ValueToAtom(env->ctx, key->val);
    if (atom == JS_ATOM_NULL) {
        capture_js_exception(env);
        return set_last_error(env, napi_pending_exception, "invalid property key");
    }
    int rc = JS_DeleteProperty(env->ctx, object->val, atom, 0);
    JS_FreeAtom(env->ctx, atom);
    if (rc < 0) {
        capture_js_exception(env);
        return set_last_error(env, napi_pending_exception, "delete property failed");
    }
    if (result) *result = (rc != 0);
    return clear_ok(env);
}

static JSValue create_napi_fn_object(napi_env env, const char *utf8name, size_t length,
                                     napi_callback cb, void *data, bool is_class) {
    JSValue fn_proto = JS_GetFunctionProto(env->ctx);
    JSValue fn = JS_NewObjectProtoClass(env->ctx, fn_proto, env->fn_class_id);
    JS_FreeValue(env->ctx, fn_proto);
    if (JS_IsException(fn)) return JS_EXCEPTION;
    NapiFnData *d = (NapiFnData *)calloc(1, sizeof(*d));
    if (!d) {
        JS_FreeValue(env->ctx, fn);
        return JS_ThrowOutOfMemory(env->ctx);
    }
    d->env = env;
    d->cb = cb;
    d->data = data;
    d->is_class = is_class;
    JS_SetOpaque(fn, d);
    JS_SetConstructorBit(env->ctx, fn, true);
    if (utf8name) {
        size_t len = (length == NAPI_AUTO_LENGTH) ? strlen(utf8name) : length;
        JSValue name_val = JS_NewStringLen(env->ctx, utf8name, len);
        JS_DefinePropertyValueStr(env->ctx, fn, "name", name_val, JS_PROP_CONFIGURABLE);
    }
    return fn;
}

static int define_one_property(napi_env env, JSValueConst target, const napi_property_descriptor *p) {
    JSAtom atom = JS_ATOM_NULL;
    if (p->utf8name) {
        atom = JS_NewAtom(env->ctx, p->utf8name);
    } else if (p->name) {
        atom = JS_ValueToAtom(env->ctx, p->name->val);
    }
    if (atom == JS_ATOM_NULL) return -1;

    int js_flags = JS_PROP_THROW;
    if (p->attributes & napi_configurable) js_flags |= JS_PROP_CONFIGURABLE;
    if (p->attributes & napi_enumerable) js_flags |= JS_PROP_ENUMERABLE;
    if (p->attributes & napi_writable) js_flags |= JS_PROP_WRITABLE;
    /* In N-API, attributes == 0 means non-writable/non-enumerable/non-configurable,
       except JS_DefinePropertyValue needs explicit HAS_* flags when using JS_DefineProperty. */
    int rc = 0;
    if (p->getter || p->setter) {
        JSValue g = p->getter ? create_napi_fn_object(env, p->utf8name, NAPI_AUTO_LENGTH, p->getter, p->data, false) : JS_UNDEFINED;
        JSValue s = p->setter ? create_napi_fn_object(env, p->utf8name, NAPI_AUTO_LENGTH, p->setter, p->data, false) : JS_UNDEFINED;
        int acc_flags = JS_PROP_HAS_CONFIGURABLE | JS_PROP_HAS_ENUMERABLE | JS_PROP_THROW;
        if (p->attributes & napi_configurable) acc_flags |= JS_PROP_CONFIGURABLE;
        if (p->attributes & napi_enumerable) acc_flags |= JS_PROP_ENUMERABLE;
        if (p->getter) acc_flags |= JS_PROP_HAS_GET;
        if (p->setter) acc_flags |= JS_PROP_HAS_SET;
        rc = JS_DefineProperty(env->ctx, target, atom, JS_UNDEFINED, g, s, acc_flags);
        JS_FreeValue(env->ctx, g);
        JS_FreeValue(env->ctx, s);
    } else if (p->method) {
        JSValue fn = create_napi_fn_object(env, p->utf8name, NAPI_AUTO_LENGTH, p->method, p->data, false);
        if (JS_IsException(fn)) {
            JS_FreeAtom(env->ctx, atom);
            return -1;
        }
        rc = JS_DefinePropertyValue(env->ctx, target, atom, fn, js_flags);
    } else {
        JSValue val = p->value ? JS_DupValue(env->ctx, p->value->val) : JS_UNDEFINED;
        rc = JS_DefinePropertyValue(env->ctx, target, atom, val, js_flags);
    }
    JS_FreeAtom(env->ctx, atom);
    return rc;
}

VAEL_NAPI_EXPORT napi_status napi_define_properties(
    napi_env env, napi_value object, size_t property_count,
    const napi_property_descriptor *properties) {
    CHECK_ENV(env);
    CHECK_ARG(env, object);
    if (property_count > 0) CHECK_ARG(env, properties);
    if (!JS_IsObject(object->val)) {
        return set_last_error(env, napi_object_expected, "object expected");
    }
    for (size_t i = 0; i < property_count; i++) {
        if (define_one_property(env, object->val, &properties[i]) < 0) {
            capture_js_exception(env);
            return set_last_error(env, napi_pending_exception, "define property failed");
        }
    }
    return clear_ok(env);
}

VAEL_NAPI_EXPORT napi_status napi_create_array(napi_env env, napi_value *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, result);
    JSValue arr = JS_NewArray(env->ctx);
    if (JS_IsException(arr)) {
        capture_js_exception(env);
        return set_last_error(env, napi_pending_exception, "failed to create array");
    }
    RETURN_HANDLE(env, arr, result);
}

VAEL_NAPI_EXPORT napi_status napi_create_array_with_length(
    napi_env env, size_t length, napi_value *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, result);
    if (length > (size_t)UINT32_MAX) {
        return set_last_error(env, napi_invalid_arg, "array length exceeds uint32_max");
    }
    JSValue arr = JS_NewArray(env->ctx);
    if (JS_IsException(arr)) {
        capture_js_exception(env);
        return set_last_error(env, napi_pending_exception, "failed to create array");
    }
    if (length > 0) {
        if (JS_SetLength(env->ctx, arr, (int64_t)length) < 0) {
            JS_FreeValue(env->ctx, arr);
            capture_js_exception(env);
            return set_last_error(env, napi_pending_exception, "failed to set array length");
        }
    }
    RETURN_HANDLE(env, arr, result);
}

VAEL_NAPI_EXPORT napi_status napi_set_element(
    napi_env env, napi_value object, uint32_t index, napi_value value) {
    CHECK_ENV(env);
    CHECK_ARG(env, object);
    CHECK_ARG(env, value);
    if (!JS_IsObject(object->val)) {
        return set_last_error(env, napi_object_expected, "object expected");
    }
    int rc = JS_SetPropertyUint32(env->ctx, object->val, index, JS_DupValue(env->ctx, value->val));
    if (rc < 0) {
        capture_js_exception(env);
        return set_last_error(env, napi_pending_exception, "set element failed");
    }
    return clear_ok(env);
}

VAEL_NAPI_EXPORT napi_status napi_get_element(
    napi_env env, napi_value object, uint32_t index, napi_value *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, object);
    CHECK_ARG(env, result);
    if (!JS_IsObject(object->val)) {
        return set_last_error(env, napi_object_expected, "object expected");
    }
    JSValue v = JS_GetPropertyUint32(env->ctx, object->val, index);
    if (JS_IsException(v)) {
        capture_js_exception(env);
        return set_last_error(env, napi_pending_exception, "get element failed");
    }
    RETURN_HANDLE(env, v, result);
}

VAEL_NAPI_EXPORT napi_status napi_get_array_length(
    napi_env env, napi_value value, uint32_t *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, value);
    CHECK_ARG(env, result);
    if (!JS_IsArray(value->val)) {
        return set_last_error(env, napi_array_expected, "array expected");
    }
    int64_t len = 0;
    if (JS_GetLength(env->ctx, value->val, &len) < 0) {
        capture_js_exception(env);
        return set_last_error(env, napi_pending_exception, "get array length failed");
    }
    *result = (uint32_t)len;
    return clear_ok(env);
}

VAEL_NAPI_EXPORT napi_status napi_is_array(
    napi_env env, napi_value value, bool *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, value);
    CHECK_ARG(env, result);
    *result = JS_IsArray(value->val);
    return clear_ok(env);
}

/* --- Buffers & ArrayBuffers --- */

static napi_status create_buffer_common(
    napi_env env, size_t length, void *data, napi_finalize finalize_cb,
    void *finalize_hint, bool free_with_libc, napi_value *result) {
    if (length > 0 && !data) {
        return set_last_error(env, napi_invalid_arg, "null data for non-empty buffer");
    }
    NapiExtBufData *d = (NapiExtBufData *)calloc(1, sizeof(*d));
    if (!d) {
        if (free_with_libc && data) free(data);
        return set_last_error(env, napi_generic_failure, "out of memory");
    }
    d->env = env;
    d->orig_data = data;
    d->finalize = finalize_cb;
    d->hint = finalize_hint;
    d->free_with_libc = free_with_libc;
    d->uses_sentinel = (data == NULL);

    uint8_t *ab_ptr = data ? (uint8_t *)data : &g_empty_buf_sentinel;
    JSValue ab = JS_NewArrayBuffer(env->ctx, ab_ptr, length, 0,
                                   napi_ext_buf_realloc, d, false);
    if (JS_IsException(ab)) {
        /* JS_NewArrayBuffer did not take ownership on failure. */
        if (free_with_libc && data) free(data);
        free(d);
        capture_js_exception(env);
        return set_last_error(env, napi_pending_exception, "failed to create buffer backing");
    }
    /* From this point, `ab` owns `d` and `ab_ptr` exclusively. */
    JSValueConst args[1] = { ab };
    JSValue u8 = JS_NewTypedArray(env->ctx, 1, args, JS_TYPED_ARRAY_UINT8);
    if (JS_IsException(u8)) {
        /* Do not invoke user external finalizer when returning an error. */
        d->finalize = NULL;
        JS_FreeValue(env->ctx, ab);
        capture_js_exception(env);
        return set_last_error(env, napi_pending_exception, "failed to create buffer view");
    }
    JS_FreeValue(env->ctx, ab);
    JS_DefinePropertyValue(env->ctx, u8, env->buffer_atom, JS_TRUE, 0);
    RETURN_HANDLE(env, u8, result);
}

VAEL_NAPI_EXPORT napi_status napi_create_buffer(
    napi_env env, size_t size, void **data, napi_value *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, result);
    void *buf = calloc(size > 0 ? size : 1, 1);
    if (!buf) return set_last_error(env, napi_generic_failure, "out of memory");
    napi_status st = create_buffer_common(env, size, buf, NULL, NULL, true, result);
    if (st != napi_ok) {
        return st;
    }
    if (data) *data = buf;
    return st;
}

VAEL_NAPI_EXPORT napi_status napi_create_buffer_copy(
    napi_env env, size_t length, const void *data, void **result_data, napi_value *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, result);
    if (length > 0) CHECK_ARG(env, data);
    void *buf = malloc(length > 0 ? length : 1);
    if (!buf) return set_last_error(env, napi_generic_failure, "out of memory");
    if (length > 0) memcpy(buf, data, length);
    napi_status st = create_buffer_common(env, length, buf, NULL, NULL, true, result);
    if (st != napi_ok) {
        return st;
    }
    if (result_data) *result_data = buf;
    return st;
}

VAEL_NAPI_EXPORT napi_status napi_create_external_buffer(
    napi_env env, size_t length, void *data, napi_finalize finalize_cb,
    void *finalize_hint, napi_value *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, result);
    return create_buffer_common(env, length, data, finalize_cb, finalize_hint, false, result);
}

VAEL_NAPI_EXPORT napi_status napi_get_buffer_info(
    napi_env env, napi_value value, void **data, size_t *length) {
    CHECK_ENV(env);
    CHECK_ARG(env, value);
    size_t byte_offset = 0, byte_len = 0, bpe = 0;
    JSValue ab = JS_GetTypedArrayBuffer(env->ctx, value->val, &byte_offset, &byte_len, &bpe);
    if (JS_IsException(ab)) {
        JS_FreeValue(env->ctx, JS_GetException(env->ctx));
        return set_last_error(env, napi_invalid_arg, "expected buffer");
    }
    size_t ab_len = 0;
    uint8_t *ptr = JS_GetArrayBuffer(env->ctx, &ab_len, ab);
    JS_FreeValue(env->ctx, ab);
    if (!ptr && byte_len > 0) {
        return set_last_error(env, napi_invalid_arg, "detached buffer");
    }
    if (data) *data = ptr ? (ptr + byte_offset) : NULL;
    if (length) *length = byte_len;
    return clear_ok(env);
}

VAEL_NAPI_EXPORT napi_status napi_is_buffer(
    napi_env env, napi_value value, bool *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, value);
    CHECK_ARG(env, result);
    if (!JS_IsObject(value->val)) {
        *result = false;
        return clear_ok(env);
    }
    int has = JS_HasProperty(env->ctx, value->val, env->buffer_atom);
    *result = (has == 1);
    return clear_ok(env);
}

VAEL_NAPI_EXPORT napi_status napi_create_arraybuffer(
    napi_env env, size_t byte_length, void **data, napi_value *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, result);
    void *buf = calloc(byte_length > 0 ? byte_length : 1, 1);
    if (!buf) return set_last_error(env, napi_generic_failure, "out of memory");
    NapiExtBufData *d = (NapiExtBufData *)calloc(1, sizeof(*d));
    if (!d) {
        free(buf);
        return set_last_error(env, napi_generic_failure, "out of memory");
    }
    d->env = env;
    d->orig_data = buf;
    d->free_with_libc = true;
    d->uses_sentinel = false;
    JSValue ab = JS_NewArrayBuffer(env->ctx, (uint8_t *)buf, byte_length, 0,
                                   napi_ext_buf_realloc, d, false);
    if (JS_IsException(ab)) {
        free(d);
        free(buf);
        capture_js_exception(env);
        return set_last_error(env, napi_pending_exception, "failed to create arraybuffer");
    }
    napi_value h = new_handle(env, ab);
    if (!h) return set_last_error(env, napi_generic_failure, "out of memory");
    if (data) *data = buf;
    *result = h;
    return clear_ok(env);
}

VAEL_NAPI_EXPORT napi_status napi_get_arraybuffer_info(
    napi_env env, napi_value arraybuffer, void **data, size_t *byte_length) {
    CHECK_ENV(env);
    CHECK_ARG(env, arraybuffer);
    if (!JS_IsArrayBuffer(arraybuffer->val)) {
        return set_last_error(env, napi_arraybuffer_expected, "arraybuffer expected");
    }
    size_t len = 0;
    uint8_t *ptr = JS_GetArrayBuffer(env->ctx, &len, arraybuffer->val);
    if (data) *data = ptr;
    if (byte_length) *byte_length = len;
    return clear_ok(env);
}

VAEL_NAPI_EXPORT napi_status napi_is_arraybuffer(
    napi_env env, napi_value value, bool *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, value);
    CHECK_ARG(env, result);
    *result = JS_IsArrayBuffer(value->val);
    return clear_ok(env);
}

/* --- Functions & Classes --- */

VAEL_NAPI_EXPORT napi_status napi_create_function(
    napi_env env, const char *utf8name, size_t length,
    napi_callback cb, void *data, napi_value *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, cb);
    CHECK_ARG(env, result);
    JSValue fn = create_napi_fn_object(env, utf8name, length, cb, data, false);
    if (JS_IsException(fn)) {
        capture_js_exception(env);
        return set_last_error(env, napi_pending_exception, "failed to create function");
    }
    RETURN_HANDLE(env, fn, result);
}

VAEL_NAPI_EXPORT napi_status napi_call_function(
    napi_env env, napi_value recv, napi_value func,
    size_t argc, const napi_value *argv, napi_value *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, recv);
    CHECK_ARG(env, func);
    if (argc > 0) CHECK_ARG(env, argv);
    if (!JS_IsFunction(env->ctx, func->val)) {
        return set_last_error(env, napi_function_expected, "function expected");
    }
    JSValueConst stack_args[16];
    JSValueConst *js_argv = stack_args;
    if (argc > 16) {
        js_argv = (JSValueConst *)malloc(argc * sizeof(*js_argv));
        if (!js_argv) return set_last_error(env, napi_generic_failure, "out of memory");
    }
    for (size_t i = 0; i < argc; i++) {
        js_argv[i] = argv[i] ? argv[i]->val : JS_UNDEFINED;
    }
    JSValue res = JS_Call(env->ctx, func->val, recv->val, (int)argc, js_argv);
    if (js_argv != stack_args) free(js_argv);
    if (JS_IsException(res)) {
        capture_js_exception(env);
        return set_last_error(env, napi_pending_exception, "function threw exception");
    }
    if (result) {
        RETURN_HANDLE(env, res, result);
    } else {
        JS_FreeValue(env->ctx, res);
    }
    return clear_ok(env);
}

VAEL_NAPI_EXPORT napi_status napi_get_cb_info(
    napi_env env, napi_callback_info cbinfo, size_t *argc,
    napi_value *argv, napi_value *this_arg, void **data) {
    CHECK_ENV(env);
    CHECK_ARG(env, cbinfo);
    size_t actual = cbinfo->argc > 0 ? (size_t)cbinfo->argc : 0;
    if (argv && argc) {
        size_t cap = *argc;
        size_t copy = actual < cap ? actual : cap;
        for (size_t i = 0; i < copy; i++) {
            argv[i] = new_handle(env, JS_DupValue(env->ctx, cbinfo->argv[i]));
            if (!argv[i]) return set_last_error(env, napi_generic_failure, "out of memory");
        }
        for (size_t i = copy; i < cap; i++) {
            argv[i] = new_handle(env, JS_UNDEFINED);
            if (!argv[i]) return set_last_error(env, napi_generic_failure, "out of memory");
        }
    }
    if (argc) {
        *argc = actual;
    }
    if (this_arg) {
        *this_arg = new_handle(env, JS_DupValue(env->ctx, cbinfo->receiver));
        if (!*this_arg) return set_last_error(env, napi_generic_failure, "out of memory");
    }
    if (data) {
        *data = cbinfo->data;
    }
    return clear_ok(env);
}

VAEL_NAPI_EXPORT napi_status napi_get_new_target(
    napi_env env, napi_callback_info cbinfo, napi_value *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, cbinfo);
    CHECK_ARG(env, result);
    if (JS_IsUndefined(cbinfo->new_target)) {
        *result = NULL;
    } else {
        RETURN_HANDLE(env, JS_DupValue(env->ctx, cbinfo->new_target), result);
    }
    return clear_ok(env);
}

VAEL_NAPI_EXPORT napi_status napi_define_class(
    napi_env env, const char *utf8name, size_t length,
    napi_callback constructor, void *data,
    size_t property_count, const napi_property_descriptor *properties,
    napi_value *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, constructor);
    CHECK_ARG(env, result);
    if (property_count > 0) CHECK_ARG(env, properties);

    JSValue ctor = create_napi_fn_object(env, utf8name, length, constructor, data, true);
    if (JS_IsException(ctor)) {
        capture_js_exception(env);
        return set_last_error(env, napi_pending_exception, "failed to create constructor");
    }
    JSValue proto = JS_NewObject(env->ctx);
    if (JS_IsException(proto)) {
        JS_FreeValue(env->ctx, ctor);
        capture_js_exception(env);
        return set_last_error(env, napi_pending_exception, "failed to create prototype");
    }
    JS_SetConstructor(env->ctx, ctor, proto);

    for (size_t i = 0; i < property_count; i++) {
        JSValueConst target = (properties[i].attributes & napi_static) ? ctor : proto;
        if (define_one_property(env, target, &properties[i]) < 0) {
            JS_FreeValue(env->ctx, proto);
            JS_FreeValue(env->ctx, ctor);
            capture_js_exception(env);
            return set_last_error(env, napi_pending_exception, "define class property failed");
        }
    }
    JS_FreeValue(env->ctx, proto);
    RETURN_HANDLE(env, ctor, result);
}

VAEL_NAPI_EXPORT napi_status napi_create_reference(
    napi_env env, napi_value value, uint32_t initial_refcount, napi_ref *result);

VAEL_NAPI_EXPORT napi_status napi_wrap(
    napi_env env, napi_value js_object, void *native_object,
    napi_finalize finalize_cb, void *finalize_hint, napi_ref *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, js_object);
    if (!JS_IsObject(js_object->val)) {
        return set_last_error(env, napi_object_expected, "object expected");
    }
    JSValue holder = JS_NewObjectClass(env->ctx, env->wrap_holder_class_id);
    if (JS_IsException(holder)) {
        capture_js_exception(env);
        return set_last_error(env, napi_pending_exception, "failed to create wrap holder");
    }
    NapiWrapData *d = (NapiWrapData *)calloc(1, sizeof(*d));
    if (!d) {
        JS_FreeValue(env->ctx, holder);
        return set_last_error(env, napi_generic_failure, "out of memory");
    }
    d->env = env;
    d->data = native_object;
    d->finalize = finalize_cb;
    d->hint = finalize_hint;
    d->detached = false;
    JS_SetOpaque(holder, d);

    int rc = JS_DefinePropertyValue(env->ctx, js_object->val, env->wrap_atom, holder,
                                    JS_PROP_CONFIGURABLE | JS_PROP_WRITABLE);
    if (rc < 0) {
        capture_js_exception(env);
        return set_last_error(env, napi_pending_exception, "failed to attach wrap");
    }
    if (result) {
        return napi_create_reference(env, js_object, 0, result);
    }
    return clear_ok(env);
}

VAEL_NAPI_EXPORT napi_status napi_unwrap(
    napi_env env, napi_value js_object, void **result) {
    CHECK_ENV(env);
    CHECK_ARG(env, js_object);
    CHECK_ARG(env, result);
    if (!JS_IsObject(js_object->val)) {
        return set_last_error(env, napi_object_expected, "object expected");
    }
    JSPropertyDescriptor desc;
    int rc = JS_GetOwnProperty(env->ctx, &desc, js_object->val, env->wrap_atom);
    if (rc < 0) {
        capture_js_exception(env);
        return set_last_error(env, napi_pending_exception, "unwrap lookup failed");
    }
    if (rc == 0) {
        return set_last_error(env, napi_invalid_arg, "object is not wrapped");
    }
    NapiWrapData *d = (NapiWrapData *)JS_GetOpaque(desc.value, env->wrap_holder_class_id);
    JS_FreeValue(env->ctx, desc.value);
    JS_FreeValue(env->ctx, desc.getter);
    JS_FreeValue(env->ctx, desc.setter);
    if (!d || d->detached) {
        return set_last_error(env, napi_invalid_arg, "object is not wrapped");
    }
    *result = d->data;
    return clear_ok(env);
}

VAEL_NAPI_EXPORT napi_status napi_remove_wrap(
    napi_env env, napi_value js_object, void **result) {
    CHECK_ENV(env);
    CHECK_ARG(env, js_object);
    if (!JS_IsObject(js_object->val)) {
        return set_last_error(env, napi_object_expected, "object expected");
    }
    JSPropertyDescriptor desc;
    int rc = JS_GetOwnProperty(env->ctx, &desc, js_object->val, env->wrap_atom);
    if (rc < 0) {
        capture_js_exception(env);
        return set_last_error(env, napi_pending_exception, "remove_wrap lookup failed");
    }
    if (rc == 0) {
        return set_last_error(env, napi_invalid_arg, "object is not wrapped");
    }
    NapiWrapData *d = (NapiWrapData *)JS_GetOpaque(desc.value, env->wrap_holder_class_id);
    if (!d || d->detached) {
        JS_FreeValue(env->ctx, desc.value);
        JS_FreeValue(env->ctx, desc.getter);
        JS_FreeValue(env->ctx, desc.setter);
        return set_last_error(env, napi_invalid_arg, "object is not wrapped");
    }
    void *data = d->data;
    d->detached = true;
    JS_FreeValue(env->ctx, desc.value);
    JS_FreeValue(env->ctx, desc.getter);
    JS_FreeValue(env->ctx, desc.setter);
    JS_DeleteProperty(env->ctx, js_object->val, env->wrap_atom, 0);
    if (result) *result = data;
    return clear_ok(env);
}

VAEL_NAPI_EXPORT napi_status napi_new_instance(
    napi_env env, napi_value constructor, size_t argc,
    const napi_value *argv, napi_value *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, constructor);
    CHECK_ARG(env, result);
    if (argc > 0) CHECK_ARG(env, argv);
    if (!JS_IsConstructor(env->ctx, constructor->val)) {
        return set_last_error(env, napi_function_expected, "constructor expected");
    }
    JSValueConst stack_args[16];
    JSValueConst *js_argv = stack_args;
    if (argc > 16) {
        js_argv = (JSValueConst *)malloc(argc * sizeof(*js_argv));
        if (!js_argv) return set_last_error(env, napi_generic_failure, "out of memory");
    }
    for (size_t i = 0; i < argc; i++) {
        js_argv[i] = argv[i] ? argv[i]->val : JS_UNDEFINED;
    }
    JSValue inst = JS_CallConstructor(env->ctx, constructor->val, (int)argc, js_argv);
    if (js_argv != stack_args) free(js_argv);
    if (JS_IsException(inst)) {
        capture_js_exception(env);
        return set_last_error(env, napi_pending_exception, "constructor threw exception");
    }
    RETURN_HANDLE(env, inst, result);
}

VAEL_NAPI_EXPORT napi_status napi_instanceof(
    napi_env env, napi_value object, napi_value constructor, bool *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, object);
    CHECK_ARG(env, constructor);
    CHECK_ARG(env, result);
    int rc = JS_IsInstanceOf(env->ctx, object->val, constructor->val);
    if (rc < 0) {
        capture_js_exception(env);
        return set_last_error(env, napi_pending_exception, "instanceof failed");
    }
    *result = (rc != 0);
    return clear_ok(env);
}

/* --- Errors & Exceptions --- */

static napi_status create_error_kind(
    napi_env env, int kind, napi_value code, napi_value msg, napi_value *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, msg);
    CHECK_ARG(env, result);
    if (code != NULL && !JS_IsUndefined(code->val) && !JS_IsString(code->val)) {
        return set_last_error(env, napi_string_expected, "error code must be a string");
    }
    if (!JS_IsString(msg->val)) {
        return set_last_error(env, napi_string_expected, "error message must be a string");
    }
    const char *msg_cstr = JS_ToCString(env->ctx, msg->val);
    if (!msg_cstr) {
        capture_js_exception(env);
        return set_last_error(env, napi_pending_exception, "failed to read error message");
    }
    JSValue err;
    if (kind == 1) {
        err = JS_NewTypeError(env->ctx, "%s", msg_cstr);
    } else if (kind == 2) {
        err = JS_NewRangeError(env->ctx, "%s", msg_cstr);
    } else {
        err = JS_NewPlainError(env->ctx, "%s", msg_cstr);
    }
    JS_FreeCString(env->ctx, msg_cstr);
    if (JS_IsException(err)) {
        capture_js_exception(env);
        return set_last_error(env, napi_pending_exception, "failed to create error");
    }
    if (code != NULL && JS_IsString(code->val)) {
        JS_SetPropertyStr(env->ctx, err, "code", JS_DupValue(env->ctx, code->val));
    }
    RETURN_HANDLE(env, err, result);
}

VAEL_NAPI_EXPORT napi_status napi_create_error(
    napi_env env, napi_value code, napi_value msg, napi_value *result) {
    return create_error_kind(env, 0, code, msg, result);
}

VAEL_NAPI_EXPORT napi_status napi_create_type_error(
    napi_env env, napi_value code, napi_value msg, napi_value *result) {
    return create_error_kind(env, 1, code, msg, result);
}

VAEL_NAPI_EXPORT napi_status napi_create_range_error(
    napi_env env, napi_value code, napi_value msg, napi_value *result) {
    return create_error_kind(env, 2, code, msg, result);
}

VAEL_NAPI_EXPORT napi_status napi_throw(napi_env env, napi_value error) {
    CHECK_ENV(env);
    CHECK_ARG(env, error);
    set_pending_exception(env, JS_DupValue(env->ctx, error->val));
    return clear_ok(env);
}

static napi_status throw_error_kind(napi_env env, int kind, const char *code, const char *msg) {
    CHECK_ENV(env);
    CHECK_ARG(env, msg);
    JSValue err;
    if (kind == 1) err = JS_NewTypeError(env->ctx, "%s", msg);
    else if (kind == 2) err = JS_NewRangeError(env->ctx, "%s", msg);
    else err = JS_NewPlainError(env->ctx, "%s", msg);
    if (JS_IsException(err)) {
        capture_js_exception(env);
        return set_last_error(env, napi_pending_exception, "failed to create error");
    }
    if (code) {
        JS_SetPropertyStr(env->ctx, err, "code", JS_NewString(env->ctx, code));
    }
    set_pending_exception(env, err);
    return clear_ok(env);
}

VAEL_NAPI_EXPORT napi_status napi_throw_error(napi_env env, const char *code, const char *msg) {
    return throw_error_kind(env, 0, code, msg);
}

VAEL_NAPI_EXPORT napi_status napi_throw_type_error(napi_env env, const char *code, const char *msg) {
    return throw_error_kind(env, 1, code, msg);
}

VAEL_NAPI_EXPORT napi_status napi_throw_range_error(napi_env env, const char *code, const char *msg) {
    return throw_error_kind(env, 2, code, msg);
}

VAEL_NAPI_EXPORT napi_status napi_is_exception_pending(napi_env env, bool *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, result);
    *result = env->has_pending_exception || JS_HasException(env->ctx);
    return clear_ok(env);
}

VAEL_NAPI_EXPORT napi_status napi_get_and_clear_last_exception(napi_env env, napi_value *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, result);
    if (env->has_pending_exception) {
        JSValue exc = env->pending_exception;
        env->pending_exception = JS_UNDEFINED;
        env->has_pending_exception = false;
        RETURN_HANDLE(env, exc, result);
    } else if (JS_HasException(env->ctx)) {
        RETURN_HANDLE(env, JS_GetException(env->ctx), result);
    } else {
        RETURN_HANDLE(env, JS_UNDEFINED, result);
    }
}

VAEL_NAPI_EXPORT napi_status napi_get_last_error_info(
    napi_env env, const napi_extended_error_info **result) {
    /* Must NOT overwrite env->last_error on entry! */
    if (!env) return napi_invalid_arg;
    if (!is_owner_thread(env)) return napi_cannot_run_js;
    if (!result) return napi_invalid_arg;
    if (!env->last_error.error_message) {
        env->last_error.error_message = "ok";
    }
    *result = &env->last_error;
    return napi_ok;
}

/* --- Promises --- */

VAEL_NAPI_EXPORT napi_status napi_create_promise(
    napi_env env, napi_deferred *deferred, napi_value *promise) {
    CHECK_ENV(env);
    CHECK_ARG(env, deferred);
    CHECK_ARG(env, promise);
    JSValue funcs[2];
    JSValue p = JS_NewPromiseCapability(env->ctx, funcs);
    if (JS_IsException(p)) {
        capture_js_exception(env);
        return set_last_error(env, napi_pending_exception, "failed to create promise");
    }
    struct napi_deferred__ *d = (struct napi_deferred__ *)calloc(1, sizeof(*d));
    if (!d) {
        JS_FreeValue(env->ctx, funcs[0]);
        JS_FreeValue(env->ctx, funcs[1]);
        JS_FreeValue(env->ctx, p);
        return set_last_error(env, napi_generic_failure, "out of memory");
    }
    napi_value ph = new_handle(env, p);
    if (!ph) {
        JS_FreeValue(env->ctx, funcs[0]);
        JS_FreeValue(env->ctx, funcs[1]);
        free(d);
        return set_last_error(env, napi_generic_failure, "out of memory");
    }
    d->env = env;
    d->resolve_fn = funcs[0];
    d->reject_fn = funcs[1];
    *deferred = d;
    *promise = ph;
    return clear_ok(env);
}

VAEL_NAPI_EXPORT napi_status napi_resolve_deferred(
    napi_env env, napi_deferred deferred, napi_value resolution) {
    CHECK_ENV(env);
    CHECK_ARG(env, deferred);
    CHECK_ARG(env, resolution);
    JSValueConst arg = resolution->val;
    JSValue res = JS_Call(env->ctx, deferred->resolve_fn, JS_UNDEFINED, 1, &arg);
    JS_FreeValue(env->ctx, deferred->resolve_fn);
    JS_FreeValue(env->ctx, deferred->reject_fn);
    free(deferred);
    if (JS_IsException(res)) {
        capture_js_exception(env);
        return set_last_error(env, napi_pending_exception, "resolve deferred failed");
    }
    JS_FreeValue(env->ctx, res);
    return clear_ok(env);
}

VAEL_NAPI_EXPORT napi_status napi_reject_deferred(
    napi_env env, napi_deferred deferred, napi_value rejection) {
    CHECK_ENV(env);
    CHECK_ARG(env, deferred);
    CHECK_ARG(env, rejection);
    JSValueConst arg = rejection->val;
    JSValue res = JS_Call(env->ctx, deferred->reject_fn, JS_UNDEFINED, 1, &arg);
    JS_FreeValue(env->ctx, deferred->resolve_fn);
    JS_FreeValue(env->ctx, deferred->reject_fn);
    free(deferred);
    if (JS_IsException(res)) {
        capture_js_exception(env);
        return set_last_error(env, napi_pending_exception, "reject deferred failed");
    }
    JS_FreeValue(env->ctx, res);
    return clear_ok(env);
}

VAEL_NAPI_EXPORT napi_status napi_is_promise(
    napi_env env, napi_value value, bool *is_promise) {
    CHECK_ENV(env);
    CHECK_ARG(env, value);
    CHECK_ARG(env, is_promise);
    *is_promise = JS_IsPromise(value->val);
    return clear_ok(env);
}

/* --- References --- */

static NapiWeakTracker *get_or_attach_weak_tracker(napi_env env, JSValueConst obj) {
    JSPropertyDescriptor desc;
    int own = JS_GetOwnProperty(env->ctx, &desc, obj, env->weak_atom);
    if (own == 1) {
        NapiWeakTracker *tr = (NapiWeakTracker *)JS_GetOpaque(desc.value, env->weak_tracker_class_id);
        JS_FreeValue(env->ctx, desc.value);
        JS_FreeValue(env->ctx, desc.getter);
        JS_FreeValue(env->ctx, desc.setter);
        if (tr) return tr;
    } else if (own < 0) {
        JS_FreeValue(env->ctx, JS_GetException(env->ctx));
        return NULL;
    }

    JSValue holder = JS_NewObjectClass(env->ctx, env->weak_tracker_class_id);
    if (JS_IsException(holder)) {
        JS_FreeValue(env->ctx, JS_GetException(env->ctx));
        return NULL;
    }
    NapiWeakTracker *tr = (NapiWeakTracker *)calloc(1, sizeof(*tr));
    if (!tr) {
        JS_FreeValue(env->ctx, holder);
        return NULL;
    }
    JS_SetOpaque(holder, tr);
    int rc = JS_DefinePropertyValue(env->ctx, obj, env->weak_atom, holder,
                                    JS_PROP_CONFIGURABLE | JS_PROP_WRITABLE);
    if (rc < 0) {
        JS_FreeValue(env->ctx, JS_GetException(env->ctx));
        return NULL;
    }
    return tr;
}

static void unlink_ref_from_tracker(struct napi_ref__ *ref) {
    if (!ref->tracker) return;
    if (ref->tracker_prev) ref->tracker_prev->tracker_next = ref->tracker_next;
    else ref->tracker->refs_head = ref->tracker_next;
    if (ref->tracker_next) ref->tracker_next->tracker_prev = ref->tracker_prev;
    ref->tracker = NULL;
    ref->tracker_prev = NULL;
    ref->tracker_next = NULL;
}

VAEL_NAPI_EXPORT napi_status napi_create_reference(
    napi_env env, napi_value value, uint32_t initial_refcount, napi_ref *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, value);
    CHECK_ARG(env, result);
    struct napi_ref__ *r = (struct napi_ref__ *)calloc(1, sizeof(*r));
    if (!r) return set_last_error(env, napi_generic_failure, "out of memory");
    r->env = env;
    r->refcount = initial_refcount;
    r->val = (initial_refcount > 0) ? JS_DupValue(env->ctx, value->val) : JS_UNDEFINED;
    r->weak_val = JS_UNDEFINED;
    if (JS_IsObject(value->val)) {
        NapiWeakTracker *tr = get_or_attach_weak_tracker(env, value->val);
        if (!tr) {
            if (initial_refcount > 0) JS_FreeValue(env->ctx, r->val);
            free(r);
            return set_last_error(env, napi_generic_failure, "failed to attach weak tracker");
        }
        r->is_object = true;
        r->alive = true;
        r->weak_val = value->val;
        r->tracker = tr;
        r->tracker_next = tr->refs_head;
        if (tr->refs_head) tr->refs_head->tracker_prev = r;
        tr->refs_head = r;
    }
    r->next = env->refs;
    if (env->refs) env->refs->prev = r;
    env->refs = r;
    *result = r;
    return clear_ok(env);
}

VAEL_NAPI_EXPORT napi_status napi_delete_reference(napi_env env, napi_ref ref) {
    CHECK_ENV(env);
    CHECK_ARG(env, ref);
    unlink_ref_from_tracker(ref);
    if (ref->prev) ref->prev->next = ref->next;
    else env->refs = ref->next;
    if (ref->next) ref->next->prev = ref->prev;
    if (ref->refcount > 0) {
        JS_FreeValue(env->ctx, ref->val);
    }
    free(ref);
    return clear_ok(env);
}

VAEL_NAPI_EXPORT napi_status napi_get_reference_value(
    napi_env env, napi_ref ref, napi_value *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, ref);
    CHECK_ARG(env, result);
    if (ref->refcount > 0) {
        RETURN_HANDLE(env, JS_DupValue(env->ctx, ref->val), result);
    }
    if (ref->is_object && ref->alive) {
        RETURN_HANDLE(env, JS_DupValue(env->ctx, ref->weak_val), result);
    }
    *result = NULL;
    return clear_ok(env);
}

VAEL_NAPI_EXPORT napi_status napi_reference_ref(
    napi_env env, napi_ref ref, uint32_t *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, ref);
    if (ref->refcount == 0) {
        if (!ref->is_object || !ref->alive) {
            return set_last_error(env, napi_generic_failure, "referenced object was garbage collected");
        }
        ref->val = JS_DupValue(env->ctx, ref->weak_val);
    }
    ref->refcount++;
    if (result) *result = ref->refcount;
    return clear_ok(env);
}

VAEL_NAPI_EXPORT napi_status napi_reference_unref(
    napi_env env, napi_ref ref, uint32_t *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, ref);
    if (ref->refcount == 0) {
        return set_last_error(env, napi_generic_failure, "refcount already zero");
    }
    ref->refcount--;
    if (ref->refcount == 0) {
        JS_FreeValue(env->ctx, ref->val);
        ref->val = JS_UNDEFINED;
    }
    if (result) *result = ref->refcount;
    return clear_ok(env);
}

/* --- Async Work --- */

#ifdef _WIN32
static DWORD WINAPI async_work_thread_proc(LPVOID arg) {
#else
static void *async_work_thread_proc(void *arg) {
#endif
    struct napi_async_work__ *w = (struct napi_async_work__ *)arg;
    if (w->execute) {
        w->execute(w->env, w->data);
    }
    napi_env env = w->env;
    vael_mutex_lock(&env->mutex);
    w->state = 2;
    w->next_completed = NULL;
    if (env->completed_works_tail) {
        env->completed_works_tail->next_completed = w;
        env->completed_works_tail = w;
    } else {
        env->completed_works_head = w;
        env->completed_works_tail = w;
    }
    vael_cond_broadcast(&env->cond);
    vael_mutex_unlock(&env->mutex);
#ifdef _WIN32
    return 0;
#else
    return NULL;
#endif
}

VAEL_NAPI_EXPORT napi_status napi_create_async_work(
    napi_env env, napi_value async_resource, napi_value async_resource_name,
    napi_async_execute_callback execute, napi_async_complete_callback complete,
    void *data, napi_async_work *result) {
    (void)async_resource;
    (void)async_resource_name;
    CHECK_ENV(env);
    CHECK_ARG(env, execute);
    CHECK_ARG(env, result);
    struct napi_async_work__ *w = (struct napi_async_work__ *)calloc(1, sizeof(*w));
    if (!w) return set_last_error(env, napi_generic_failure, "out of memory");
    w->env = env;
    w->execute = execute;
    w->complete = complete;
    w->data = data;
    w->state = 0;
    *result = w;
    return clear_ok(env);
}

VAEL_NAPI_EXPORT napi_status napi_queue_async_work(napi_env env, napi_async_work work) {
    CHECK_ENV(env);
    CHECK_ARG(env, work);
    vael_mutex_lock(&env->mutex);
    if (work->state != 0) {
        vael_mutex_unlock(&env->mutex);
        return set_last_error(env, napi_generic_failure, "async work is not in idle state");
    }
    if (env->active_async_works >= VAEL_NAPI_MAX_CONCURRENT_ASYNC_THREADS) {
        vael_mutex_unlock(&env->mutex);
        return set_last_error(env, napi_queue_full, "async work thread limit reached");
    }
    work->state = 1;
    env->active_async_works++;
    vael_mutex_unlock(&env->mutex);

#ifdef _WIN32
    work->worker = CreateThread(NULL, 0, async_work_thread_proc, work, 0, NULL);
    if (!work->worker) {
        vael_mutex_lock(&env->mutex);
        env->active_async_works--;
        work->state = 0;
        vael_mutex_unlock(&env->mutex);
        return set_last_error(env, napi_generic_failure, "CreateThread failed");
    }
#else
    if (pthread_create(&work->worker, NULL, async_work_thread_proc, work) != 0) {
        vael_mutex_lock(&env->mutex);
        env->active_async_works--;
        work->state = 0;
        vael_mutex_unlock(&env->mutex);
        return set_last_error(env, napi_generic_failure, "pthread_create failed");
    }
#endif
    work->thread_started = true;
    return clear_ok(env);
}

VAEL_NAPI_EXPORT napi_status napi_cancel_async_work(napi_env env, napi_async_work work) {
    CHECK_ENV(env);
    CHECK_ARG(env, work);
    vael_mutex_lock(&env->mutex);
    if (work->state != 0) {
        vael_mutex_unlock(&env->mutex);
        return set_last_error(env, napi_generic_failure, "async work already started");
    }
    work->state = 4;
    vael_mutex_unlock(&env->mutex);
    return clear_ok(env);
}

VAEL_NAPI_EXPORT napi_status napi_delete_async_work(napi_env env, napi_async_work work) {
    CHECK_ENV(env);
    CHECK_ARG(env, work);
    vael_mutex_lock(&env->mutex);
    if (work->state == 1) {
        vael_mutex_unlock(&env->mutex);
        return set_last_error(env, napi_generic_failure, "cannot delete running async work");
    }
    if (work->state == 2) {
        struct napi_async_work__ **pp = &env->completed_works_head;
        struct napi_async_work__ *prev = NULL;
        while (*pp) {
            if (*pp == work) {
                *pp = work->next_completed;
                if (env->completed_works_tail == work) {
                    env->completed_works_tail = prev;
                }
                work->next_completed = NULL;
                if (env->active_async_works > 0) env->active_async_works--;
                break;
            }
            prev = *pp;
            pp = &(*pp)->next_completed;
        }
        work->state = 3;
        vael_cond_broadcast(&env->cond);
    }
    vael_mutex_unlock(&env->mutex);

    if (work->thread_started) {
#ifdef _WIN32
        WaitForSingleObject(work->worker, INFINITE);
        CloseHandle(work->worker);
#else
        pthread_join(work->worker, NULL);
#endif
        work->thread_started = false;
    }
    free(work);
    return clear_ok(env);
}

/* --- Thread-Safe Functions (TSFN) --- */

VAEL_NAPI_EXPORT napi_status napi_create_threadsafe_function(
    napi_env env, napi_value func, napi_value async_resource, napi_value async_resource_name,
    size_t max_queue_size, size_t initial_thread_count, void *thread_finalize_data,
    napi_finalize thread_finalize_cb, void *context,
    napi_threadsafe_function_call_js call_js_cb, napi_threadsafe_function *result) {
    (void)async_resource;
    (void)async_resource_name;
    CHECK_ENV(env);
    CHECK_ARG(env, result);
    if (initial_thread_count == 0) {
        return set_last_error(env, napi_invalid_arg, "initial_thread_count must be > 0");
    }
    if (!func && !call_js_cb) {
        return set_last_error(env, napi_invalid_arg, "func or call_js_cb required");
    }
    struct napi_threadsafe_function__ *tsfn =
        (struct napi_threadsafe_function__ *)calloc(1, sizeof(*tsfn));
    if (!tsfn) return set_last_error(env, napi_generic_failure, "out of memory");
    tsfn->env = env;
    tsfn->js_fn = func ? JS_DupValue(env->ctx, func->val) : JS_UNDEFINED;
    tsfn->max_queue_size = max_queue_size;
    tsfn->thread_count = initial_thread_count;
    tsfn->finalize_data = thread_finalize_data;
    tsfn->finalize_cb = thread_finalize_cb;
    tsfn->context = context;
    tsfn->call_js_cb = call_js_cb;
    tsfn->refed = true;

    vael_mutex_lock(&env->mutex);
    tsfn->next = env->tsfns;
    env->tsfns = tsfn;
    env->active_refed_tsfns++;
    vael_mutex_unlock(&env->mutex);

    *result = tsfn;
    return clear_ok(env);
}

VAEL_NAPI_EXPORT napi_status napi_get_threadsafe_function_context(
    napi_threadsafe_function func, void **result) {
    if (!func || !result) return napi_invalid_arg;
    *result = func->context;
    return napi_ok;
}

VAEL_NAPI_EXPORT napi_status napi_call_threadsafe_function(
    napi_threadsafe_function func, void *data, napi_threadsafe_function_call_mode is_blocking) {
    if (!func || !func->env) return napi_invalid_arg;
    napi_env env = func->env;
    vael_mutex_lock(&env->mutex);
    if (func->closing || func->aborted) {
        vael_mutex_unlock(&env->mutex);
        return napi_closing;
    }
    if (func->max_queue_size > 0 && func->queue_len >= func->max_queue_size) {
        if (is_blocking == napi_tsfn_nonblocking) {
            vael_mutex_unlock(&env->mutex);
            return napi_queue_full;
        }
        if (is_owner_thread(env)) {
            vael_mutex_unlock(&env->mutex);
            return napi_would_deadlock;
        }
        while (!func->closing && !func->aborted && func->queue_len >= func->max_queue_size) {
            vael_cond_wait(&env->cond, &env->mutex);
        }
        if (func->closing || func->aborted) {
            vael_mutex_unlock(&env->mutex);
            return napi_closing;
        }
    }
    TsfnItem *item = (TsfnItem *)malloc(sizeof(*item));
    if (!item) {
        vael_mutex_unlock(&env->mutex);
        return napi_generic_failure;
    }
    item->data = data;
    item->next = NULL;
    if (func->tail) {
        func->tail->next = item;
        func->tail = item;
    } else {
        func->head = item;
        func->tail = item;
    }
    func->queue_len++;
    vael_cond_broadcast(&env->cond);
    vael_mutex_unlock(&env->mutex);
    return napi_ok;
}

VAEL_NAPI_EXPORT napi_status napi_acquire_threadsafe_function(napi_threadsafe_function func) {
    if (!func || !func->env) return napi_invalid_arg;
    napi_env env = func->env;
    vael_mutex_lock(&env->mutex);
    if (func->closing || func->aborted) {
        vael_mutex_unlock(&env->mutex);
        return napi_closing;
    }
    func->thread_count++;
    vael_mutex_unlock(&env->mutex);
    return napi_ok;
}

VAEL_NAPI_EXPORT napi_status napi_release_threadsafe_function(
    napi_threadsafe_function func, napi_threadsafe_function_release_mode mode) {
    if (!func || !func->env) return napi_invalid_arg;
    napi_env env = func->env;
    TsfnItem *aborted_items = NULL;
    napi_threadsafe_function_call_js abort_cb = NULL;
    void *abort_ctx = NULL;
    bool did_abort_drain = false;

    vael_mutex_lock(&env->mutex);
    if (func->thread_count > 0) {
        func->thread_count--;
    }
    if (mode == napi_tsfn_abort) {
        func->aborted = true;
        func->closing = true;
        aborted_items = func->head;
        func->head = NULL;
        func->tail = NULL;
        func->queue_len = 0;
        abort_cb = func->call_js_cb;
        abort_ctx = func->context;
        if (aborted_items) {
            func->aborting++;
            did_abort_drain = true;
        }
    } else if (func->thread_count == 0) {
        func->closing = true;
    }
    vael_cond_broadcast(&env->cond);
    vael_mutex_unlock(&env->mutex);

    while (aborted_items) {
        TsfnItem *next = aborted_items->next;
        if (abort_cb) {
            abort_cb(NULL, NULL, abort_ctx, aborted_items->data);
        }
        free(aborted_items);
        aborted_items = next;
    }

    if (did_abort_drain) {
        vael_mutex_lock(&env->mutex);
        if (func->aborting > 0) func->aborting--;
        vael_cond_broadcast(&env->cond);
        vael_mutex_unlock(&env->mutex);
    }
    return napi_ok;
}

VAEL_NAPI_EXPORT napi_status napi_ref_threadsafe_function(
    napi_env env, napi_threadsafe_function func) {
    CHECK_ENV(env);
    CHECK_ARG(env, func);
    vael_mutex_lock(&env->mutex);
    if (!func->refed && !func->finalized) {
        func->refed = true;
        env->active_refed_tsfns++;
    }
    vael_mutex_unlock(&env->mutex);
    return clear_ok(env);
}

VAEL_NAPI_EXPORT napi_status napi_unref_threadsafe_function(
    napi_env env, napi_threadsafe_function func) {
    CHECK_ENV(env);
    CHECK_ARG(env, func);
    vael_mutex_lock(&env->mutex);
    if (func->refed && !func->finalized) {
        func->refed = false;
        if (env->active_refed_tsfns > 0) env->active_refed_tsfns--;
        vael_cond_broadcast(&env->cond);
    }
    vael_mutex_unlock(&env->mutex);
    return clear_ok(env);
}

/* --- Env Lifecycle, Version & Instance Data --- */

VAEL_NAPI_EXPORT napi_status napi_get_version(napi_env env, uint32_t *result) {
    CHECK_ENV(env);
    CHECK_ARG(env, result);
    *result = VAEL_NAPI_ABI_VERSION;
    return clear_ok(env);
}

VAEL_NAPI_EXPORT napi_status napi_get_node_version(
    napi_env env, const napi_node_version **version) {
    CHECK_ENV(env);
    CHECK_ARG(env, version);
    *version = &g_node_version;
    return clear_ok(env);
}

VAEL_NAPI_EXPORT napi_status napi_set_instance_data(
    napi_env env, void *data, napi_finalize finalize_cb, void *finalize_hint) {
    CHECK_ENV(env);
    if (env->has_instance_data && env->instance_finalize) {
        env->instance_finalize(env, env->instance_data, env->instance_hint);
    }
    env->instance_data = data;
    env->instance_finalize = finalize_cb;
    env->instance_hint = finalize_hint;
    env->has_instance_data = true;
    return clear_ok(env);
}

VAEL_NAPI_EXPORT napi_status napi_get_instance_data(napi_env env, void **data) {
    CHECK_ENV(env);
    CHECK_ARG(env, data);
    *data = env->instance_data;
    return clear_ok(env);
}

VAEL_NAPI_EXPORT napi_status napi_add_env_cleanup_hook(
    napi_env env, void (*fun)(void *arg), void *arg) {
    CHECK_ENV(env);
    CHECK_ARG(env, fun);
    NapiCleanupHook *h = (NapiCleanupHook *)malloc(sizeof(*h));
    if (!h) return set_last_error(env, napi_generic_failure, "out of memory");
    h->hook = fun;
    h->arg = arg;
    h->next = env->cleanup_hooks;
    env->cleanup_hooks = h;
    return clear_ok(env);
}

VAEL_NAPI_EXPORT napi_status napi_remove_env_cleanup_hook(
    napi_env env, void (*fun)(void *arg), void *arg) {
    CHECK_ENV(env);
    CHECK_ARG(env, fun);
    NapiCleanupHook **pp = &env->cleanup_hooks;
    while (*pp) {
        if ((*pp)->hook == fun && (*pp)->arg == arg) {
            NapiCleanupHook *dead = *pp;
            *pp = dead->next;
            free(dead);
            return clear_ok(env);
        }
        pp = &(*pp)->next;
    }
    return clear_ok(env);
}

/* ========================================================================= */
/* Retain all exported N-API symbols & RTLD_GLOBAL bridge when needed        */
/* ========================================================================= */

#define VAEL_NAPI_STATUS_FUNCS(X) \
    X(napi_open_handle_scope, (void *a, void *b), (a, b)) \
    X(napi_close_handle_scope, (void *a, void *b), (a, b)) \
    X(napi_open_escapable_handle_scope, (void *a, void *b), (a, b)) \
    X(napi_close_escapable_handle_scope, (void *a, void *b), (a, b)) \
    X(napi_escape_handle, (void *a, void *b, void *c, void *d), (a, b, c, d)) \
    X(napi_get_undefined, (void *a, void *b), (a, b)) \
    X(napi_get_null, (void *a, void *b), (a, b)) \
    X(napi_get_boolean, (void *a, bool b, void *c), (a, b, c)) \
    X(napi_get_global, (void *a, void *b), (a, b)) \
    X(napi_create_int32, (void *a, int32_t b, void *c), (a, b, c)) \
    X(napi_create_uint32, (void *a, uint32_t b, void *c), (a, b, c)) \
    X(napi_create_int64, (void *a, int64_t b, void *c), (a, b, c)) \
    X(napi_create_double, (void *a, double b, void *c), (a, b, c)) \
    X(napi_create_string_utf8, (void *a, const void *b, size_t c, void *d), (a, b, c, d)) \
    X(napi_create_string_utf16, (void *a, const void *b, size_t c, void *d), (a, b, c, d)) \
    X(napi_create_string_latin1, (void *a, const void *b, size_t c, void *d), (a, b, c, d)) \
    X(napi_create_symbol, (void *a, void *b, void *c), (a, b, c)) \
    X(napi_create_external, (void *a, void *b, void *c, void *d, void *e), (a, b, c, d, e)) \
    X(napi_get_value_external, (void *a, void *b, void *c), (a, b, c)) \
    X(napi_get_value_int32, (void *a, void *b, void *c), (a, b, c)) \
    X(napi_get_value_uint32, (void *a, void *b, void *c), (a, b, c)) \
    X(napi_get_value_int64, (void *a, void *b, void *c), (a, b, c)) \
    X(napi_get_value_double, (void *a, void *b, void *c), (a, b, c)) \
    X(napi_get_value_bool, (void *a, void *b, void *c), (a, b, c)) \
    X(napi_get_value_string_utf8, (void *a, void *b, void *c, size_t d, void *e), (a, b, c, d, e)) \
    X(napi_get_value_string_utf16, (void *a, void *b, void *c, size_t d, void *e), (a, b, c, d, e)) \
    X(napi_typeof, (void *a, void *b, void *c), (a, b, c)) \
    X(napi_strict_equals, (void *a, void *b, void *c, void *d), (a, b, c, d)) \
    X(napi_create_object, (void *a, void *b), (a, b)) \
    X(napi_set_named_property, (void *a, void *b, const void *c, void *d), (a, b, c, d)) \
    X(napi_get_named_property, (void *a, void *b, const void *c, void *d), (a, b, c, d)) \
    X(napi_has_named_property, (void *a, void *b, const void *c, void *d), (a, b, c, d)) \
    X(napi_set_property, (void *a, void *b, void *c, void *d), (a, b, c, d)) \
    X(napi_get_property, (void *a, void *b, void *c, void *d), (a, b, c, d)) \
    X(napi_has_property, (void *a, void *b, void *c, void *d), (a, b, c, d)) \
    X(napi_delete_property, (void *a, void *b, void *c, void *d), (a, b, c, d)) \
    X(napi_define_properties, (void *a, void *b, size_t c, const void *d), (a, b, c, d)) \
    X(napi_create_array, (void *a, void *b), (a, b)) \
    X(napi_create_array_with_length, (void *a, size_t b, void *c), (a, b, c)) \
    X(napi_set_element, (void *a, void *b, uint32_t c, void *d), (a, b, c, d)) \
    X(napi_get_element, (void *a, void *b, uint32_t c, void *d), (a, b, c, d)) \
    X(napi_get_array_length, (void *a, void *b, void *c), (a, b, c)) \
    X(napi_is_array, (void *a, void *b, void *c), (a, b, c)) \
    X(napi_create_buffer, (void *a, size_t b, void *c, void *d), (a, b, c, d)) \
    X(napi_create_buffer_copy, (void *a, size_t b, const void *c, void *d, void *e), (a, b, c, d, e)) \
    X(napi_create_external_buffer, (void *a, size_t b, void *c, void *d, void *e, void *f), (a, b, c, d, e, f)) \
    X(napi_get_buffer_info, (void *a, void *b, void *c, void *d), (a, b, c, d)) \
    X(napi_is_buffer, (void *a, void *b, void *c), (a, b, c)) \
    X(napi_create_arraybuffer, (void *a, size_t b, void *c, void *d), (a, b, c, d)) \
    X(napi_get_arraybuffer_info, (void *a, void *b, void *c, void *d), (a, b, c, d)) \
    X(napi_is_arraybuffer, (void *a, void *b, void *c), (a, b, c)) \
    X(napi_create_function, (void *a, const void *b, size_t c, void *d, void *e, void *f), (a, b, c, d, e, f)) \
    X(napi_call_function, (void *a, void *b, void *c, size_t d, const void *e, void *f), (a, b, c, d, e, f)) \
    X(napi_get_cb_info, (void *a, void *b, void *c, void *d, void *e, void *f), (a, b, c, d, e, f)) \
    X(napi_get_new_target, (void *a, void *b, void *c), (a, b, c)) \
    X(napi_define_class, (void *a, const void *b, size_t c, void *d, void *e, size_t f, const void *g, void *h), (a, b, c, d, e, f, g, h)) \
    X(napi_wrap, (void *a, void *b, void *c, void *d, void *e, void *f), (a, b, c, d, e, f)) \
    X(napi_unwrap, (void *a, void *b, void *c), (a, b, c)) \
    X(napi_remove_wrap, (void *a, void *b, void *c), (a, b, c)) \
    X(napi_new_instance, (void *a, void *b, size_t c, const void *d, void *e), (a, b, c, d, e)) \
    X(napi_instanceof, (void *a, void *b, void *c, void *d), (a, b, c, d)) \
    X(napi_throw, (void *a, void *b), (a, b)) \
    X(napi_throw_error, (void *a, const void *b, const void *c), (a, b, c)) \
    X(napi_throw_type_error, (void *a, const void *b, const void *c), (a, b, c)) \
    X(napi_throw_range_error, (void *a, const void *b, const void *c), (a, b, c)) \
    X(napi_create_error, (void *a, void *b, void *c, void *d), (a, b, c, d)) \
    X(napi_create_type_error, (void *a, void *b, void *c, void *d), (a, b, c, d)) \
    X(napi_create_range_error, (void *a, void *b, void *c, void *d), (a, b, c, d)) \
    X(napi_is_exception_pending, (void *a, void *b), (a, b)) \
    X(napi_get_and_clear_last_exception, (void *a, void *b), (a, b)) \
    X(napi_get_last_error_info, (void *a, void *b), (a, b)) \
    X(napi_create_promise, (void *a, void *b, void *c), (a, b, c)) \
    X(napi_resolve_deferred, (void *a, void *b, void *c), (a, b, c)) \
    X(napi_reject_deferred, (void *a, void *b, void *c), (a, b, c)) \
    X(napi_is_promise, (void *a, void *b, void *c), (a, b, c)) \
    X(napi_create_reference, (void *a, void *b, uint32_t c, void *d), (a, b, c, d)) \
    X(napi_delete_reference, (void *a, void *b), (a, b)) \
    X(napi_get_reference_value, (void *a, void *b, void *c), (a, b, c)) \
    X(napi_reference_ref, (void *a, void *b, void *c), (a, b, c)) \
    X(napi_reference_unref, (void *a, void *b, void *c), (a, b, c)) \
    X(napi_create_async_work, (void *a, void *b, void *c, void *d, void *e, void *f, void *g), (a, b, c, d, e, f, g)) \
    X(napi_queue_async_work, (void *a, void *b), (a, b)) \
    X(napi_delete_async_work, (void *a, void *b), (a, b)) \
    X(napi_cancel_async_work, (void *a, void *b), (a, b)) \
    X(napi_create_threadsafe_function, (void *a, void *b, void *c, void *d, size_t e, size_t f, void *g, void *h, void *i, void *j, void *k), (a, b, c, d, e, f, g, h, i, j, k)) \
    X(napi_call_threadsafe_function, (void *a, void *b, int c), (a, b, c)) \
    X(napi_release_threadsafe_function, (void *a, int b), (a, b)) \
    X(napi_acquire_threadsafe_function, (void *a), (a)) \
    X(napi_get_threadsafe_function_context, (void *a, void *b), (a, b)) \
    X(napi_ref_threadsafe_function, (void *a, void *b), (a, b)) \
    X(napi_unref_threadsafe_function, (void *a, void *b), (a, b)) \
    X(napi_get_version, (void *a, void *b), (a, b)) \
    X(napi_get_node_version, (void *a, void *b), (a, b)) \
    X(napi_set_instance_data, (void *a, void *b, void *c, void *d), (a, b, c, d)) \
    X(napi_get_instance_data, (void *a, void *b), (a, b)) \
    X(napi_add_env_cleanup_hook, (void *a, void *b, void *c), (a, b, c)) \
    X(napi_remove_env_cleanup_hook, (void *a, void *b, void *c), (a, b, c))

static const void *const vael_napi_export_table[] = {
    (const void *)napi_module_register,
#define VAEL_TBL_ENTRY(name, params, args) (const void *)name,
    VAEL_NAPI_STATUS_FUNCS(VAEL_TBL_ENTRY)
#undef VAEL_TBL_ENTRY
};

#ifndef _WIN32
static _Atomic uintptr_t vael_napi_retain_sink = 0;
#else
static volatile uintptr_t vael_napi_retain_sink = 0;
#endif

#ifndef _WIN32
static pthread_mutex_t g_bridge_mutex = PTHREAD_MUTEX_INITIALIZER;
static bool g_bridge_ready = false;

/* Allowlist for the bridge compiler: a bare `cc`/`clang`/`gcc` name, or an
 * absolute path whose basename is one of those, with no shell
 * metacharacters or whitespace anywhere in the value. */
static bool vael_cc_allowed(const char *cc) {
    if (!cc || cc[0] == '\0') return false;
    for (const char *p = cc; *p != '\0'; p++) {
        unsigned char c = (unsigned char)*p;
        if (c <= 0x20u || c == 0x7fu) return false;
        if (strchr(";|&$`\"'()<>*?~#\\", c) != NULL) return false;
    }
    const char *base = strrchr(cc, '/');
    base = base ? base + 1 : cc;
    if (strchr(cc, '/') != NULL && cc[0] != '/') return false;
    return strcmp(base, "cc") == 0 || strcmp(base, "clang") == 0 || strcmp(base, "gcc") == 0;
}

/* If the host executable was linked without -rdynamic (so napi_* symbols are
 * not in .dynsym), lazily build and dlopen(RTLD_GLOBAL) a tiny typed-thunk
 * bridge that tail-calls directly into vael_napi_export_table[]. */
static int ensure_global_napi_exports(uint8_t *err_buf, size_t err_cap, size_t *err_len) {
    pthread_mutex_lock(&g_bridge_mutex);
    if (g_bridge_ready) {
        pthread_mutex_unlock(&g_bridge_mutex);
        return 0;
    }
    if (dlsym(RTLD_DEFAULT, "napi_get_version") != NULL) {
        g_bridge_ready = true;
        pthread_mutex_unlock(&g_bridge_mutex);
        return 0;
    }

    const char *tmp_base = getenv("TMPDIR");
    if (!tmp_base || tmp_base[0] == '\0') tmp_base = "/tmp";
    char dir_tmpl[512];
    int n_dir = snprintf(dir_tmpl, sizeof(dir_tmpl), "%s/vaeljs-napi-bridge-XXXXXX", tmp_base);
    if (n_dir < 0 || (size_t)n_dir >= sizeof(dir_tmpl)) {
        pthread_mutex_unlock(&g_bridge_mutex);
        write_err_cstr("TMPDIR path too long for N-API symbol bridge", err_buf, err_cap, err_len);
        return -1;
    }
    char *dir = mkdtemp(dir_tmpl);
    if (!dir) {
        pthread_mutex_unlock(&g_bridge_mutex);
        write_err_cstr("mkdtemp failed for N-API symbol bridge", err_buf, err_cap, err_len);
        return -1;
    }

    char c_path[600], so_path[600];
    int n_c = snprintf(c_path, sizeof(c_path), "%s/bridge.c", dir);
    int n_so = snprintf(so_path, sizeof(so_path), "%s/bridge.so", dir);
    if (n_c < 0 || (size_t)n_c >= sizeof(c_path) || n_so < 0 || (size_t)n_so >= sizeof(so_path)) {
        rmdir(dir);
        pthread_mutex_unlock(&g_bridge_mutex);
        write_err_cstr("bridge path too long for N-API symbol bridge", err_buf, err_cap, err_len);
        return -1;
    }

    FILE *fp = fopen(c_path, "w");
    if (!fp) {
        rmdir(dir);
        pthread_mutex_unlock(&g_bridge_mutex);
        write_err_cstr("fopen failed for N-API symbol bridge", err_buf, err_cap, err_len);
        return -1;
    }

    fprintf(fp,
        "#include <stdbool.h>\n"
        "#include <stddef.h>\n"
        "#include <stdint.h>\n"
        "static const void *const *T;\n"
        "__attribute__((visibility(\"default\"))) void vael_napi_bind_table(const void *const *t) { T = t; }\n"
        "__attribute__((visibility(\"default\"))) void napi_module_register(void *a) {\n"
        "    ((void (*)(void *))T[0])(a);\n"
        "}\n"
    );
    size_t idx = 1;
#define VAEL_EMIT_THUNK(name, params, args) \
    fprintf(fp, \
        "__attribute__((visibility(\"default\"))) int " #name " " #params " {\n" \
        "    return ((int (*)" #params ")T[%zu])" #args ";\n" \
        "}\n", idx++);
    VAEL_NAPI_STATUS_FUNCS(VAEL_EMIT_THUNK)
#undef VAEL_EMIT_THUNK
    bool write_err = ferror(fp) != 0;
    if (fclose(fp) != 0 || write_err) {
        unlink(c_path);
        rmdir(dir);
        pthread_mutex_unlock(&g_bridge_mutex);
        write_err_cstr("failed writing N-API symbol bridge source", err_buf, err_cap, err_len);
        return -1;
    }

    const char *cc = getenv("CC");
    if (!cc || cc[0] == '\0') cc = "cc";
    if (!vael_cc_allowed(cc)) {
        unlink(c_path);
        rmdir(dir);
        pthread_mutex_unlock(&g_bridge_mutex);
        write_err_cstr("CC value is not an allowed compiler for N-API symbol bridge", err_buf, err_cap, err_len);
        return -1;
    }

    pid_t pid = fork();
    if (pid < 0) {
        unlink(c_path);
        rmdir(dir);
        pthread_mutex_unlock(&g_bridge_mutex);
        write_err_cstr("fork failed for N-API symbol bridge", err_buf, err_cap, err_len);
        return -1;
    }
    if (pid == 0) {
        for (int fd = 3; fd < 1024; fd++) close(fd);
        char *argv[] = {
            (char *)cc, "-shared", "-fPIC", "-O2", "-o", so_path, c_path, NULL
        };
        execvp(cc, argv);
        _exit(127);
    }
    int status = 0;
    pid_t waited = -1;
    while ((waited = waitpid(pid, &status, 0)) < 0) {
        if (errno != EINTR) break;
    }
    unlink(c_path);
    if (waited < 0 || !WIFEXITED(status) || WEXITSTATUS(status) != 0) {
        unlink(so_path);
        rmdir(dir);
        pthread_mutex_unlock(&g_bridge_mutex);
        write_err_cstr("cc failed building N-API symbol bridge", err_buf, err_cap, err_len);
        return -1;
    }

    void *h = dlopen(so_path, RTLD_NOW | RTLD_GLOBAL);
    unlink(so_path);
    rmdir(dir);
    if (!h) {
        const char *derr = dlerror();
        pthread_mutex_unlock(&g_bridge_mutex);
        write_err_cstr(derr ? derr : "dlopen failed for N-API symbol bridge", err_buf, err_cap, err_len);
        return -1;
    }
    typedef void (*bind_fn)(const void *const *);
    bind_fn bind = (bind_fn)dlsym(h, "vael_napi_bind_table");
    if (!bind) {
        dlclose(h);
        pthread_mutex_unlock(&g_bridge_mutex);
        write_err_cstr("dlsym vael_napi_bind_table failed", err_buf, err_cap, err_len);
        return -1;
    }
    bind(vael_napi_export_table);
    g_bridge_ready = true;
    pthread_mutex_unlock(&g_bridge_mutex);
    return 0;
}
#endif

/* ========================================================================= */
/* Blood Host Bridge (`vael_napi_*`)                                         */
/* ========================================================================= */

uint32_t vael_napi_abi_version(void) {
    return VAEL_NAPI_ABI_VERSION;
}

uint64_t vael_napi_env_new(void) {
    /* Force linker retention of all exported napi_* symbols. */
    uintptr_t retain_val = (uintptr_t)vael_napi_export_table[0] ^
                           (uintptr_t)(sizeof(vael_napi_export_table) / sizeof(vael_napi_export_table[0]));
#ifndef _WIN32
    atomic_store_explicit(&vael_napi_retain_sink, retain_val, memory_order_relaxed);
#else
    vael_napi_retain_sink = retain_val;
#endif

    napi_env env = (napi_env)calloc(1, sizeof(*env));
    if (!env) return 0;

    env->rt = JS_NewRuntime();
    if (!env->rt) {
        free(env);
        return 0;
    }
    JS_SetRuntimeOpaque(env->rt, env);

    env->ctx = JS_NewContext(env->rt);
    if (!env->ctx) {
        JS_FreeRuntime(env->rt);
        free(env);
        return 0;
    }
    JS_SetContextOpaque(env->ctx, env);
    env->owner_thread = vael_current_thread();
    env->pending_exception = JS_UNDEFINED;
    env->last_error.error_message = "ok";

    vael_mutex_init(&env->mutex);
    vael_cond_init(&env->cond);

    /* Register custom classes */
    static const JSClassDef fn_def = {
        .class_name = "NapiFunction",
        .finalizer = napi_fn_finalizer,
        .call = napi_fn_call,
    };
    JS_NewClassID(env->rt, &env->fn_class_id);
    JS_NewClass(env->rt, env->fn_class_id, &fn_def);

    static const JSClassDef ext_def = {
        .class_name = "NapiExternal",
        .finalizer = napi_external_finalizer,
    };
    JS_NewClassID(env->rt, &env->external_class_id);
    JS_NewClass(env->rt, env->external_class_id, &ext_def);

    static const JSClassDef wrap_def = {
        .class_name = "NapiWrapHolder",
        .finalizer = napi_wrap_holder_finalizer,
    };
    JS_NewClassID(env->rt, &env->wrap_holder_class_id);
    JS_NewClass(env->rt, env->wrap_holder_class_id, &wrap_def);

    static const JSClassDef weak_def = {
        .class_name = "NapiWeakTracker",
        .finalizer = napi_weak_tracker_finalizer,
    };
    JS_NewClassID(env->rt, &env->weak_tracker_class_id);
    JS_NewClass(env->rt, env->weak_tracker_class_id, &weak_def);

    env->wrap_sym = JS_NewPrivateSymbol(env->ctx, "napi_wrap");
    env->wrap_atom = JS_ValueToAtom(env->ctx, env->wrap_sym);
    env->buffer_sym = JS_NewPrivateSymbol(env->ctx, "napi_is_buffer");
    env->buffer_atom = JS_ValueToAtom(env->ctx, env->buffer_sym);
    env->weak_sym = JS_NewPrivateSymbol(env->ctx, "napi_weak");
    env->weak_atom = JS_ValueToAtom(env->ctx, env->weak_sym);

    /* Root internal handle scope */
    if (!push_scope_internal(env, false, true)) {
        JS_FreeAtom(env->ctx, env->wrap_atom);
        JS_FreeValue(env->ctx, env->wrap_sym);
        JS_FreeAtom(env->ctx, env->buffer_atom);
        JS_FreeValue(env->ctx, env->buffer_sym);
        JS_FreeAtom(env->ctx, env->weak_atom);
        JS_FreeValue(env->ctx, env->weak_sym);
        JS_FreeContext(env->ctx);
        JS_FreeRuntime(env->rt);
        vael_cond_destroy(&env->cond);
        vael_mutex_destroy(&env->mutex);
        free(env);
        return 0;
    }

    /* Expose globalThis.Buffer = { isBuffer } */
    JSValue global = JS_GetGlobalObject(env->ctx);
    JSValue buf_obj = JS_NewObject(env->ctx);
    JSValue is_buf_fn = JS_NewCFunction(env->ctx, js_buffer_is_buffer, "isBuffer", 1);
    JS_SetPropertyStr(env->ctx, buf_obj, "isBuffer", is_buf_fn);
    JS_SetPropertyStr(env->ctx, global, "Buffer", buf_obj);
    JS_FreeValue(env->ctx, global);

    return (uint64_t)(uintptr_t)env;
}

static bool drain_step(napi_env env) {
    bool did_work = false;

    /* 1. Drain completed async works */
    for (;;) {
        vael_mutex_lock(&env->mutex);
        struct napi_async_work__ *w = env->completed_works_head;
        if (w) {
            env->completed_works_head = w->next_completed;
            if (!env->completed_works_head) env->completed_works_tail = NULL;
            w->next_completed = NULL;
        }
        vael_mutex_unlock(&env->mutex);
        if (!w) break;

        did_work = true;
        if (w->thread_started) {
#ifdef _WIN32
            WaitForSingleObject(w->worker, INFINITE);
            CloseHandle(w->worker);
#else
            pthread_join(w->worker, NULL);
#endif
            w->thread_started = false;
        }
        w->state = 3;
        if (w->complete) {
            struct napi_handle_scope__ *s = push_scope_internal(env, false, true);
            w->complete(env, napi_ok, w->data);
            pop_scope_internal(env, s);
        }
        vael_mutex_lock(&env->mutex);
        if (env->active_async_works > 0) env->active_async_works--;
        vael_mutex_unlock(&env->mutex);
    }

    /* 2. Drain TSFN queues & finalize closed TSFNs */
    for (;;) {
        TsfnItem *item = NULL;
        bool item_aborted = false;
        napi_threadsafe_function_call_js item_cb = NULL;
        void *item_ctx = NULL;
        JSValue item_js_fn = JS_UNDEFINED;
        struct napi_threadsafe_function__ *to_finalize = NULL;

        vael_mutex_lock(&env->mutex);
        struct napi_threadsafe_function__ **pp = &env->tsfns;
        while (*pp) {
            struct napi_threadsafe_function__ *t = *pp;
            if (t->head) {
                item = t->head;
                t->head = item->next;
                if (!t->head) t->tail = NULL;
                t->queue_len--;
                item_aborted = t->aborted;
                item_cb = t->call_js_cb;
                item_ctx = t->context;
                if (!item_aborted && !JS_IsUndefined(t->js_fn)) {
                    item_js_fn = JS_DupValue(env->ctx, t->js_fn);
                }
                vael_cond_broadcast(&env->cond);
                break;
            }
            if ((t->closing || t->aborted) && t->thread_count == 0 && !t->head && t->aborting == 0) {
                *pp = t->next;
                t->finalized = true;
                if (t->refed && env->active_refed_tsfns > 0) {
                    env->active_refed_tsfns--;
                }
                to_finalize = t;
                break;
            }
            pp = &t->next;
        }
        vael_mutex_unlock(&env->mutex);

        if (item) {
            did_work = true;
            if (item_aborted) {
                if (item_cb) {
                    item_cb(NULL, NULL, item_ctx, item->data);
                }
            } else {
                struct napi_handle_scope__ *s = push_scope_internal(env, false, true);
                napi_value cb_handle = JS_IsUndefined(item_js_fn)
                    ? NULL
                    : new_handle(env, item_js_fn);
                item_js_fn = JS_UNDEFINED;
                if (item_cb) {
                    item_cb(env, cb_handle, item_ctx, item->data);
                } else if (cb_handle) {
                    JSValue r = JS_Call(env->ctx, cb_handle->val, JS_UNDEFINED, 0, NULL);
                    JS_FreeValue(env->ctx, r);
                }
                pop_scope_internal(env, s);
            }
            JS_FreeValue(env->ctx, item_js_fn);
            free(item);
            continue;
        }

        if (to_finalize) {
            did_work = true;
            if (to_finalize->finalize_cb) {
                struct napi_handle_scope__ *s = push_scope_internal(env, false, true);
                to_finalize->finalize_cb(env, to_finalize->finalize_data, to_finalize->context);
                pop_scope_internal(env, s);
            }
            JS_FreeValue(env->ctx, to_finalize->js_fn);
            free(to_finalize);
            continue;
        }
        break;
    }

    /* 3. Drain QuickJS microtask jobs */
    JSContext *pctx = NULL;
    int job_rc = 0;
    while ((job_rc = JS_ExecutePendingJob(env->rt, &pctx)) != 0) {
        did_work = true;
        if (job_rc < 0 && pctx) {
            JS_FreeValue(pctx, JS_GetException(pctx));
        }
    }

    return did_work;
}

static int32_t vael_napi_env_drain_deadline(napi_env env, int64_t deadline_ms) {
    for (;;) {
        if (drain_step(env)) {
            continue;
        }
        vael_mutex_lock(&env->mutex);
        bool has_pending = (env->active_async_works > 0) ||
                           (env->active_refed_tsfns > 0) ||
                           (env->completed_works_head != NULL);
        if (!has_pending) {
            for (struct napi_threadsafe_function__ *t = env->tsfns; t; t = t->next) {
                if (t->head || t->aborting > 0 || ((t->closing || t->aborted) && t->thread_count == 0)) {
                    has_pending = true;
                    break;
                }
            }
        }
        if (!has_pending && !JS_IsJobPending(env->rt)) {
            vael_mutex_unlock(&env->mutex);
            break;
        }
        if (has_pending) {
            if (deadline_ms >= 0) {
                int64_t remaining = deadline_ms - vael_now_ms();
                if (remaining <= 0) {
                    vael_mutex_unlock(&env->mutex);
                    return -2;
                }
                int64_t slice = remaining < 250 ? remaining : 250;
                (void)vael_cond_timedwait_ms(&env->cond, &env->mutex, slice);
            } else {
                vael_cond_wait(&env->cond, &env->mutex);
            }
        }
        vael_mutex_unlock(&env->mutex);
    }
    return 0;
}

int32_t vael_napi_env_drain(uint64_t env_ptr) {
    napi_env env = (napi_env)(uintptr_t)env_ptr;
    if (!env || !is_owner_thread(env)) return -1;
    return vael_napi_env_drain_deadline(env, -1);
}

void vael_napi_env_gc(uint64_t env_ptr) {
    napi_env env = (napi_env)(uintptr_t)env_ptr;
    if (!env || !env->rt || !is_owner_thread(env)) return;
    JS_RunGC(env->rt);
}

void vael_napi_env_free(uint64_t env_ptr) {
    napi_env env = (napi_env)(uintptr_t)env_ptr;
    if (!env || !is_owner_thread(env)) return;

    /* Bounded drain: shutdown must not hang forever on stuck async work. */
    int32_t drain_rc = vael_napi_env_drain_deadline(env, vael_now_ms() + VAEL_NAPI_ENV_FREE_DRAIN_TIMEOUT_MS);
    if (drain_rc == -2) {
        /* Still-live async work threads / TSFNs after the deadline may
         * still call into addon code and touch env/mutex/cond. Leaking
         * the env (instead of dlclose/destroy/free) keeps that code
         * mapped and the synchronisation primitives valid. */
        vael_mutex_lock(&env->mutex);
        env->shutting_down = true;
        vael_mutex_unlock(&env->mutex);
        return;
    }

    /* Close all remaining handle scopes */
    while (env->top_scope) {
        pop_scope_internal(env, env->top_scope);
    }

    /* Free pending exception */
    if (env->has_pending_exception) {
        JS_FreeValue(env->ctx, env->pending_exception);
        env->pending_exception = JS_UNDEFINED;
        env->has_pending_exception = false;
    }

    /* Free cached addon exports (keep dl_handle open until after JS_FreeRuntime) */
    for (NapiLoadedAddon *a = env->addons; a; a = a->next) {
        JS_FreeValue(env->ctx, a->exports);
        a->exports = JS_UNDEFINED;
    }

    /* Free any remaining TSFNs (e.g. unref'd ones) before freeing QuickJS context */
    struct napi_threadsafe_function__ *t = env->tsfns;
    env->tsfns = NULL;
    while (t) {
        struct napi_threadsafe_function__ *next = t->next;
        TsfnItem *it = t->head;
        while (it) {
            TsfnItem *inext = it->next;
            free(it);
            it = inext;
        }
        JS_FreeValue(env->ctx, t->js_fn);
        free(t);
        t = next;
    }

    /* Free references (unlink from weak trackers first so finalizers won't touch freed refs) */
    struct napi_ref__ *r = env->refs;
    while (r) {
        struct napi_ref__ *next = r->next;
        unlink_ref_from_tracker(r);
        if (r->refcount > 0) JS_FreeValue(env->ctx, r->val);
        free(r);
        r = next;
    }
    env->refs = NULL;

    JS_FreeAtom(env->ctx, env->wrap_atom);
    JS_FreeValue(env->ctx, env->wrap_sym);
    JS_FreeAtom(env->ctx, env->buffer_atom);
    JS_FreeValue(env->ctx, env->buffer_sym);
    JS_FreeAtom(env->ctx, env->weak_atom);
    JS_FreeValue(env->ctx, env->weak_sym);

    /* Run GC & free context/runtime while env is still valid for finalizers! */
    JS_RunGC(env->rt);
    JS_FreeContext(env->ctx);
    env->ctx = NULL;
    JS_FreeRuntime(env->rt);
    env->rt = NULL;

    /* Run env cleanup hooks in LIFO order */
    NapiCleanupHook *h = env->cleanup_hooks;
    env->cleanup_hooks = NULL;
    while (h) {
        NapiCleanupHook *next = h->next;
        if (h->hook) h->hook(h->arg);
        free(h);
        h = next;
    }

    /* Run instance data finalizer */
    if (env->has_instance_data && env->instance_finalize) {
        env->instance_finalize(env, env->instance_data, env->instance_hint);
    }

    /* Close dynamic libraries after all addon finalizers/hooks have run */
    NapiLoadedAddon *a = env->addons;
    env->addons = NULL;
    while (a) {
        NapiLoadedAddon *next = a->next;
        if (a->dl_handle) {
#ifdef _WIN32
            FreeLibrary((HMODULE)a->dl_handle);
#else
            dlclose(a->dl_handle);
#endif
        }
        free(a->path);
        free(a);
        a = next;
    }

    vael_cond_destroy(&env->cond);
    vael_mutex_destroy(&env->mutex);
    free(env);
}

/* Return codes for vael_napi_load_addon:
 *  0: ok
 * -1: invalid path / dlopen failed
 * -2: missing entrypoint
 * -3: unsupported N-API version
 * -4: initializer threw exception
 */
int32_t vael_napi_load_addon(
    uint64_t env_ptr,
    const uint8_t *path, size_t path_len,
    const uint8_t *global_name, size_t global_name_len,
    uint8_t *err_buf, size_t err_cap, size_t *err_len) {
    napi_env env = (napi_env)(uintptr_t)env_ptr;
    if (!env || !is_owner_thread(env)) {
        write_err_cstr("N-API env invalid or called from non-owner thread", err_buf, err_cap, err_len);
        return -1;
    }
    if (!path || path_len == 0) {
        write_err_cstr("invalid addon path", err_buf, err_cap, err_len);
        return -1;
    }
    char *cpath = (char *)malloc(path_len + 1);
    if (!cpath) {
        write_err_cstr("out of memory", err_buf, err_cap, err_len);
        return -1;
    }
    memcpy(cpath, path, path_len);
    cpath[path_len] = '\0';

    /* Check cache for already-loaded addon */
    for (NapiLoadedAddon *a = env->addons; a; a = a->next) {
        if (strcmp(a->path, cpath) == 0) {
            if (global_name && global_name_len > 0) {
                char *gname = (char *)malloc(global_name_len + 1);
                if (!gname) {
                    free(cpath);
                    write_err_cstr("out of memory", err_buf, err_cap, err_len);
                    return -1;
                }
                memcpy(gname, global_name, global_name_len);
                gname[global_name_len] = '\0';
                JSValue global = JS_GetGlobalObject(env->ctx);
                JS_SetPropertyStr(env->ctx, global, gname, JS_DupValue(env->ctx, a->exports));
                JS_FreeValue(env->ctx, global);
                free(gname);
            }
            free(cpath);
            return 0;
        }
    }

    tls_pending_module = NULL;

#ifdef _WIN32
    void *handle = (void *)LoadLibraryA(cpath);
    if (!handle) {
        write_err_cstr("LoadLibraryA failed", err_buf, err_cap, err_len);
        free(cpath);
        return -1;
    }
    typedef int32_t (*get_ver_fn)(void);
    typedef napi_value (*reg_fn)(napi_env, napi_value);
    get_ver_fn get_ver = (get_ver_fn)GetProcAddress((HMODULE)handle, "node_api_module_get_api_version_v1");
    reg_fn reg = (reg_fn)GetProcAddress((HMODULE)handle, "napi_register_module_v1");
#else
    if (ensure_global_napi_exports(err_buf, err_cap, err_len) != 0) {
        free(cpath);
        return -1;
    }
    void *handle = dlopen(cpath, RTLD_NOW | RTLD_LOCAL);
    if (!handle) {
        write_err_cstr(dlerror(), err_buf, err_cap, err_len);
        free(cpath);
        return -1;
    }
    typedef int32_t (*get_ver_fn)(void);
    typedef napi_value (*reg_fn)(napi_env, napi_value);
    get_ver_fn get_ver = (get_ver_fn)dlsym(handle, "node_api_module_get_api_version_v1");
    reg_fn reg = (reg_fn)dlsym(handle, "napi_register_module_v1");
#endif

    if (get_ver) {
        int32_t ver = get_ver();
        if (ver <= 0 || (uint32_t)ver > VAEL_NAPI_ABI_VERSION) {
            char msg[128];
            snprintf(msg, sizeof(msg),
                     "unsupported N-API version %d (host supports up to %u)",
                     ver, VAEL_NAPI_ABI_VERSION);
            write_err_cstr(msg, err_buf, err_cap, err_len);
            tls_pending_module = NULL;
#ifdef _WIN32
            FreeLibrary((HMODULE)handle);
#else
            dlclose(handle);
#endif
            free(cpath);
            return -3;
        }
    }

    if (!reg && tls_pending_module && tls_pending_module->nm_register_func) {
        if (tls_pending_module->nm_version <= 0 ||
            tls_pending_module->nm_version > (int)VAEL_NAPI_ABI_VERSION) {
            char msg[128];
            snprintf(msg, sizeof(msg),
                     "unsupported N-API module version %d (host supports up to %u)",
                     tls_pending_module->nm_version, VAEL_NAPI_ABI_VERSION);
            write_err_cstr(msg, err_buf, err_cap, err_len);
            tls_pending_module = NULL;
#ifdef _WIN32
            FreeLibrary((HMODULE)handle);
#else
            dlclose(handle);
#endif
            free(cpath);
            return -3;
        }
        reg = tls_pending_module->nm_register_func;
    }
    tls_pending_module = NULL;

    if (!reg) {
        write_err_cstr("missing N-API entrypoint (napi_register_module_v1 or napi_module_register)",
                       err_buf, err_cap, err_len);
#ifdef _WIN32
        FreeLibrary((HMODULE)handle);
#else
        dlclose(handle);
#endif
        free(cpath);
        return -2;
    }

    struct napi_handle_scope__ *scope = push_scope_internal(env, false, true);
    if (!scope) {
        write_err_cstr("out of memory", err_buf, err_cap, err_len);
#ifdef _WIN32
        FreeLibrary((HMODULE)handle);
#else
        dlclose(handle);
#endif
        free(cpath);
        return -1;
    }
    JSValue exports_obj = JS_NewObject(env->ctx);
    napi_value exports_handle = new_handle(env, JS_DupValue(env->ctx, exports_obj));
    if (!exports_handle) {
        JS_FreeValue(env->ctx, exports_obj);
        pop_scope_internal(env, scope);
        write_err_cstr("out of memory", err_buf, err_cap, err_len);
#ifdef _WIN32
        FreeLibrary((HMODULE)handle);
#else
        dlclose(handle);
#endif
        free(cpath);
        return -1;
    }
    napi_value res_handle = reg(env, exports_handle);

    bool threw = env->has_pending_exception || JS_HasException(env->ctx);
    if (threw) {
        JSValue exc = JS_UNDEFINED;
        if (env->has_pending_exception) {
            exc = env->pending_exception;
            env->pending_exception = JS_UNDEFINED;
            env->has_pending_exception = false;
        } else {
            exc = JS_GetException(env->ctx);
        }
        format_js_exception_to_buf(env->ctx, exc, err_buf, err_cap, err_len);
        JS_FreeValue(env->ctx, exc);
        JS_FreeValue(env->ctx, exports_obj);
        pop_scope_internal(env, scope);
#ifdef _WIN32
        FreeLibrary((HMODULE)handle);
#else
        dlclose(handle);
#endif
        free(cpath);
        return -4;
    }

    JSValue final_exports = res_handle ? JS_DupValue(env->ctx, res_handle->val) : JS_DupValue(env->ctx, exports_obj);
    JS_FreeValue(env->ctx, exports_obj);
    pop_scope_internal(env, scope);

    NapiLoadedAddon *entry = (NapiLoadedAddon *)calloc(1, sizeof(*entry));
    if (!entry) {
        JS_FreeValue(env->ctx, final_exports);
#ifdef _WIN32
        FreeLibrary((HMODULE)handle);
#else
        dlclose(handle);
#endif
        free(cpath);
        write_err_cstr("out of memory", err_buf, err_cap, err_len);
        return -1;
    }
    entry->path = cpath;
    entry->dl_handle = handle;
    entry->exports = final_exports;
    entry->next = env->addons;
    env->addons = entry;

    if (global_name && global_name_len > 0) {
        char *gname = (char *)malloc(global_name_len + 1);
        if (!gname) {
            write_err_cstr("out of memory", err_buf, err_cap, err_len);
            return -1;
        }
        memcpy(gname, global_name, global_name_len);
        gname[global_name_len] = '\0';
        JSValue global = JS_GetGlobalObject(env->ctx);
        JS_SetPropertyStr(env->ctx, global, gname, JS_DupValue(env->ctx, final_exports));
        JS_FreeValue(env->ctx, global);
        free(gname);
    }

    return 0;
}

int32_t vael_napi_env_eval(
    uint64_t env_ptr,
    const uint8_t *code, size_t code_len,
    const uint8_t *filename, size_t filename_len,
    uint8_t *out_buf, size_t out_cap, size_t *out_len,
    uint8_t *err_buf, size_t err_cap, size_t *err_len) {
    napi_env env = (napi_env)(uintptr_t)env_ptr;
    if (!env || !is_owner_thread(env)) {
        write_err_cstr("N-API env invalid or called from non-owner thread", err_buf, err_cap, err_len);
        return -1;
    }
    if (!code) {
        write_err_cstr("invalid eval arguments", err_buf, err_cap, err_len);
        return -1;
    }
    char *src = (char *)malloc(code_len + 1);
    if (!src) {
        write_err_cstr("out of memory", err_buf, err_cap, err_len);
        return -1;
    }
    memcpy(src, code, code_len);
    src[code_len] = '\0';

    char *fname = NULL;
    if (filename && filename_len > 0) {
        fname = (char *)malloc(filename_len + 1);
        if (fname) {
            memcpy(fname, filename, filename_len);
            fname[filename_len] = '\0';
        }
    }

    JSValue val = JS_Eval(env->ctx, src, code_len, fname ? fname : "<napi>", JS_EVAL_TYPE_GLOBAL);
    free(src);
    free(fname);

    if (JS_IsException(val)) {
        JSValue exc = JS_GetException(env->ctx);
        format_js_exception_to_buf(env->ctx, exc, err_buf, err_cap, err_len);
        JS_FreeValue(env->ctx, exc);
        return -2;
    }

    /* If eval returned a Promise, drain the event loop and await its settlement! */
    if (JS_IsPromise(val)) {
        vael_napi_env_drain(env_ptr);
        JSPromiseStateEnum st = JS_PromiseState(env->ctx, val);
        if (st == JS_PROMISE_REJECTED) {
            JSValue reason = JS_PromiseResult(env->ctx, val);
            format_js_exception_to_buf(env->ctx, reason, err_buf, err_cap, err_len);
            JS_FreeValue(env->ctx, reason);
            JS_FreeValue(env->ctx, val);
            return -2;
        }
        if (st == JS_PROMISE_FULFILLED) {
            JSValue res = JS_PromiseResult(env->ctx, val);
            JS_FreeValue(env->ctx, val);
            val = res;
        }
    } else {
        vael_napi_env_drain(env_ptr);
    }

    size_t slen = 0;
    const char *s = JS_ToCStringLen(env->ctx, &slen, val);
    if (s) {
        if (out_len) *out_len = slen;
        if (out_buf && out_cap > 0) {
            size_t copy = slen < out_cap ? slen : out_cap;
            memcpy(out_buf, s, copy);
        }
        JS_FreeCString(env->ctx, s);
    } else if (out_len) {
        *out_len = 0;
    }
    JS_FreeValue(env->ctx, val);
    return 0;
}
