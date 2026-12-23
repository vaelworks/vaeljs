#include <stdbool.h>
#include <stdint.h>
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#if defined(_WIN32)
#include <windows.h>
#else
#include <pthread.h>
#endif

#define VAEL_V8_OK             0
#define VAEL_V8_ERR_INVALID   -1
#define VAEL_V8_ERR_NOMEM     -2
#define VAEL_V8_ERR_EXCEPTION -3
#define VAEL_V8_ERR_PENDING   -4
#define VAEL_V8_ERR_BUF_SMALL -5

#define VAEL_V8_KIND_UNDEFINED 0
#define VAEL_V8_KIND_NULL      1
#define VAEL_V8_KIND_BOOL      2
#define VAEL_V8_KIND_NUMBER    3
#define VAEL_V8_KIND_STRING    4
#define VAEL_V8_KIND_OBJECT    5
#define VAEL_V8_KIND_FUNCTION  6
#define VAEL_V8_KIND_SYMBOL    7
#define VAEL_V8_KIND_BIGINT    8

/* V8 C ABI symbols exported by Deno's rusty_v8 (v158.1.0). */
typedef struct V8ResourceConstraints {
    size_t code_range_size_;
    size_t max_old_generation_size_;
    size_t max_young_generation_size_;
    size_t initial_old_generation_size_;
    size_t initial_young_generation_size_;
    uint64_t physical_memory_size_;
    uint32_t *stack_limit_;
} V8ResourceConstraints;

typedef struct V8SharedPtr {
    void *a;
    void *b;
} V8SharedPtr;

typedef struct V8CreateParams {
    const void *code_event_handler;
    V8ResourceConstraints constraints;
    const void *snapshot_blob;
    const void *counter_lookup_callback;
    const void *create_histogram_callback;
    const void *add_histogram_sample_callback;
    void *array_buffer_allocator;
    V8SharedPtr array_buffer_allocator_shared;
    const intptr_t *external_references;
    bool allow_atomics_wait;
    const void *fatal_error_handler;
    const void *oom_error_handler;
    const void *cpp_heap;
} V8CreateParams;

enum {
    V8_MAYBE_FALSE = 0,
    V8_MAYBE_TRUE = 1,
    V8_MAYBE_NOTHING = 2
};

enum {
    V8_PROMISE_PENDING = 0,
    V8_PROMISE_FULFILLED = 1,
    V8_PROMISE_REJECTED = 2
};

typedef const void *(*V8ResolveModuleCallback)(
    const void *context,
    const void *specifier,
    const void *import_attributes,
    const void *referrer);

extern const char *v8__V8__GetVersion(void);
extern void *v8__Platform__NewDefaultPlatform(int thread_pool_size, bool idle_task_support);
extern void v8__V8__InitializePlatform(void *platform);
extern void v8__V8__Initialize(void);

extern void *v8__ArrayBuffer__Allocator__NewDefaultAllocator(void);
extern void v8__ArrayBuffer__Allocator__DELETE(void *allocator);

extern void v8__Isolate__CreateParams__CONSTRUCT(V8CreateParams *buf);
extern size_t v8__Isolate__CreateParams__SIZEOF(void);
extern void *v8__Isolate__New(const V8CreateParams *params);
extern void v8__Isolate__Dispose(void *isolate);
extern void v8__Isolate__Enter(void *isolate);
extern void v8__Isolate__Exit(void *isolate);
extern void *v8__Isolate__GetCurrent(void);
extern void *v8__Isolate__GetData(void *isolate, uint32_t slot);
extern void v8__Isolate__SetData(void *isolate, uint32_t slot, void *data);
extern void v8__Isolate__PerformMicrotaskCheckpoint(void *isolate);
extern void v8__Isolate__LowMemoryNotification(void *isolate);
extern const void *v8__Isolate__ThrowException(void *isolate, const void *exception);

extern void v8__HandleScope__CONSTRUCT(void *buf, void *isolate);
extern void v8__HandleScope__DESTRUCT(void *self);

extern const void *v8__Global__New(void *isolate, const void *other);
extern void v8__Global__Reset(const void *data);

extern const void *v8__Context__New(void *isolate, const void *templ, const void *global_obj, void *microtask_queue);
extern void v8__Context__Enter(const void *self);
extern void v8__Context__Exit(const void *self);
extern const void *v8__Context__Global(const void *self);

extern void v8__TryCatch__CONSTRUCT(void *buf, void *isolate);
extern void v8__TryCatch__DESTRUCT(void *self);
extern bool v8__TryCatch__HasCaught(const void *self);
extern const void *v8__TryCatch__Exception(const void *self);
extern const void *v8__TryCatch__StackTrace(const void *self, const void *context);

extern void v8__ScriptOrigin__CONSTRUCT(
    void *buf,
    const void *resource_name,
    int resource_line_offset,
    int resource_column_offset,
    bool resource_is_shared_cross_origin,
    int script_id,
    const void *source_map_url,
    bool resource_is_opaque,
    bool is_wasm,
    bool is_module,
    const void *host_defined_options);

extern const void *v8__Script__Compile(const void *context, const void *source, const void *origin);
extern const void *v8__Script__Run(const void *script, const void *context);

extern void v8__ScriptCompiler__Source__CONSTRUCT(
    void *buf,
    const void *source_string,
    const void *origin,
    void *cached_data);
extern void v8__ScriptCompiler__Source__DESTRUCT(void *self);
extern const void *v8__ScriptCompiler__CompileModule(
    void *isolate,
    void *source,
    int options,
    int no_cache_reason);

extern int v8__Module__InstantiateModule(
    const void *self,
    const void *context,
    V8ResolveModuleCallback cb,
    void *source_callback);
extern const void *v8__Module__Evaluate(const void *self, const void *context);
extern const void *v8__Module__GetModuleNamespace(const void *self);

extern const void *v8__String__NewFromUtf8(void *isolate, const char *data, int new_type, int length);
extern int v8__String__Utf8Length(const void *self, void *isolate);
extern size_t v8__String__WriteUtf8_v2(
    const void *self,
    void *isolate,
    char *buffer,
    size_t capacity,
    int flags,
    size_t *processed_characters_return);

extern const void *v8__Value__ToString(const void *self, const void *context);
extern bool v8__Value__IsUndefined(const void *self);
extern bool v8__Value__IsNull(const void *self);
extern bool v8__Value__IsBoolean(const void *self);
extern bool v8__Value__IsNumber(const void *self);
extern bool v8__Value__IsString(const void *self);
extern bool v8__Value__IsSymbol(const void *self);
extern bool v8__Value__IsBigInt(const void *self);
extern bool v8__Value__IsFunction(const void *self);
extern bool v8__Value__IsPromise(const void *self);

extern const void *v8__Number__New(void *isolate, double value);
extern const void *v8__Boolean__New(void *isolate, bool value);

extern const void *v8__Object__Get(const void *self, const void *context, const void *key);
extern int v8__Object__Set(const void *self, const void *context, const void *key, const void *value);

typedef void (*V8FunctionCallback)(const void *info);
extern const void *v8__Function__New(
    const void *context,
    V8FunctionCallback callback,
    const void *data_or_null,
    int length,
    int constructor_behavior,
    int side_effect_type);
extern void *v8__FunctionCallbackInfo__GetIsolate(const void *info);
extern int v8__FunctionCallbackInfo__Length(const void *info);
extern const void *v8__FunctionCallbackInfo__Get(const void *info, int index);
extern const void *v8__Isolate__GetCurrentContext(void *isolate);

extern const void *v8__JSON__Parse(const void *context, const void *json_string);
extern const void *v8__JSON__Stringify(const void *context, const void *json_object);

extern int v8__Promise__State(const void *self);
extern const void *v8__Promise__Result(const void *self);

/* Process-wide V8 platform initialization. */
static void *g_v8_platform = NULL;

#if defined(_WIN32)
static INIT_ONCE g_v8_init_once = INIT_ONCE_STATIC_INIT;
static BOOL CALLBACK v8_init_platform_cb(PINIT_ONCE once, PVOID param, PVOID *ctx) {
    (void)once; (void)param; (void)ctx;
    g_v8_platform = v8__Platform__NewDefaultPlatform(0, false);
    v8__V8__InitializePlatform(g_v8_platform);
    v8__V8__Initialize();
    return TRUE;
}
static void ensure_v8_initialized(void) {
    InitOnceExecuteOnce(&g_v8_init_once, v8_init_platform_cb, NULL, NULL);
}
#else
static pthread_once_t g_v8_init_once = PTHREAD_ONCE_INIT;
static void v8_init_platform_once(void) {
    g_v8_platform = v8__Platform__NewDefaultPlatform(0, false);
    v8__V8__InitializePlatform(g_v8_platform);
    v8__V8__Initialize();
}
static void ensure_v8_initialized(void) {
    pthread_once(&g_v8_init_once, v8_init_platform_once);
}
#endif

typedef struct VaelV8ModuleEntry {
    char *name;
    char *source;
    size_t source_len;
    const void *compiled_global; /* v8::Global<v8::Module> pointer */
} VaelV8ModuleEntry;

typedef struct VaelV8Isolate {
    void *isolate;
    void *allocator;
    const void *context_global; /* v8::Global<v8::Context> pointer */
    VaelV8ModuleEntry *modules;
    size_t module_count;
    size_t module_cap;
    int next_script_id;
} VaelV8Isolate;

static int write_bytes(const char *src, size_t src_len,
                       uint8_t *out, size_t out_cap, size_t *out_len) {
    if (out_len) *out_len = src_len;
    if (!out || out_cap == 0) {
        return src_len == 0 ? VAEL_V8_OK : VAEL_V8_ERR_BUF_SMALL;
    }
    if (src_len > out_cap) {
        memcpy(out, src, out_cap);
        return VAEL_V8_ERR_BUF_SMALL;
    }
    if (src_len > 0) {
        memcpy(out, src, src_len);
    }
    return VAEL_V8_OK;
}

static void write_err_cstr(const char *msg, uint8_t *err_buf, size_t err_cap, size_t *err_len) {
    if (!msg) msg = "V8 error";
    size_t n = strlen(msg);
    if (err_len) *err_len = n;
    if (err_buf && err_cap > 0) {
        size_t copy = n < err_cap ? n : err_cap;
        memcpy(err_buf, msg, copy);
    }
}

static char *dup_cstr(const uint8_t *data, size_t len) {
    char *s = (char *)malloc(len + 1);
    if (!s) return NULL;
    if (len > 0 && data) {
        memcpy(s, data, len);
    }
    s[len] = '\0';
    return s;
}

static const void *v8_str(void *isolate, const char *s, size_t len) {
    return v8__String__NewFromUtf8(isolate, s ? s : "", 0, (int)len);
}

static int v8_string_to_buf(void *isolate, const void *str_val,
                            uint8_t *out, size_t out_cap, size_t *out_len) {
    if (!str_val) {
        return write_bytes("", 0, out, out_cap, out_len);
    }
    int utf8_len = v8__String__Utf8Length(str_val, isolate);
    if (utf8_len < 0) utf8_len = 0;
    size_t need = (size_t)utf8_len;
    if (out_len) *out_len = need;
    if (!out || out_cap == 0) {
        return need == 0 ? VAEL_V8_OK : VAEL_V8_ERR_BUF_SMALL;
    }
    size_t cap = need < out_cap ? need : out_cap;
    size_t processed = 0;
    v8__String__WriteUtf8_v2(str_val, isolate, (char *)out, cap, 0, &processed);
    return need > out_cap ? VAEL_V8_ERR_BUF_SMALL : VAEL_V8_OK;
}

static void format_v8_value_err(void *isolate, const void *ctx, const void *exc,
                                uint8_t *err_buf, size_t err_cap, size_t *err_len) {
    if (!exc) {
        write_err_cstr("JavaScript exception", err_buf, err_cap, err_len);
        return;
    }
    const void *str_val = v8__Value__ToString(exc, ctx);
    if (!str_val) {
        write_err_cstr("JavaScript exception", err_buf, err_cap, err_len);
        return;
    }
    size_t written = 0;
    v8_string_to_buf(isolate, str_val, err_buf, err_cap, &written);
    if (err_len) *err_len = written;
}

static void format_try_catch(void *isolate, const void *ctx, const void *tc,
                             uint8_t *err_buf, size_t err_cap, size_t *err_len) {
    const void *stack = v8__TryCatch__StackTrace(tc, ctx);
    if (stack) {
        format_v8_value_err(isolate, ctx, stack, err_buf, err_cap, err_len);
        return;
    }
    const void *exc = v8__TryCatch__Exception(tc);
    format_v8_value_err(isolate, ctx, exc, err_buf, err_cap, err_len);
}

static uint32_t v8_value_kind(const void *val) {
    if (!val || v8__Value__IsUndefined(val)) return VAEL_V8_KIND_UNDEFINED;
    if (v8__Value__IsNull(val)) return VAEL_V8_KIND_NULL;
    if (v8__Value__IsBoolean(val)) return VAEL_V8_KIND_BOOL;
    if (v8__Value__IsNumber(val)) return VAEL_V8_KIND_NUMBER;
    if (v8__Value__IsString(val)) return VAEL_V8_KIND_STRING;
    if (v8__Value__IsSymbol(val)) return VAEL_V8_KIND_SYMBOL;
    if (v8__Value__IsBigInt(val)) return VAEL_V8_KIND_BIGINT;
    if (v8__Value__IsFunction(val)) return VAEL_V8_KIND_FUNCTION;
    return VAEL_V8_KIND_OBJECT;
}

static const void *compile_module_local(VaelV8Isolate *vis,
                                        const char *code, size_t code_len,
                                        const char *name, size_t name_len) {
    const void *src_str = v8_str(vis->isolate, code, code_len);
    const void *name_str = v8_str(vis->isolate, name, name_len);
    uintptr_t origin_buf[16];
    uintptr_t source_buf[32];
    memset(origin_buf, 0, sizeof(origin_buf));
    memset(source_buf, 0, sizeof(source_buf));
    v8__ScriptOrigin__CONSTRUCT(
        origin_buf,
        name_str,
        0, 0, false,
        vis->next_script_id++,
        NULL,
        false, false, true,
        NULL);
    v8__ScriptCompiler__Source__CONSTRUCT(source_buf, src_str, origin_buf, NULL);
    const void *mod = v8__ScriptCompiler__CompileModule(vis->isolate, source_buf, 0, 0);
    v8__ScriptCompiler__Source__DESTRUCT(source_buf);
    return mod;
}

static const void *vael_v8_resolve_module(const void *context,
                                          const void *specifier,
                                          const void *import_attributes,
                                          const void *referrer) {
    (void)context;
    (void)import_attributes;
    (void)referrer;
    void *isolate = v8__Isolate__GetCurrent();
    if (!isolate) return NULL;
    VaelV8Isolate *vis = (VaelV8Isolate *)v8__Isolate__GetData(isolate, 0);
    if (!vis) return NULL;

    int spec_len = v8__String__Utf8Length(specifier, isolate);
    if (spec_len < 0) return NULL;
    char *spec = (char *)malloc((size_t)spec_len + 1);
    if (!spec) return NULL;
    size_t processed = 0;
    v8__String__WriteUtf8_v2(specifier, isolate, spec, (size_t)spec_len, 0, &processed);
    spec[spec_len] = '\0';

    const char *lookup = spec;
    if (lookup[0] == '.' && lookup[1] == '/') {
        lookup += 2;
    }

    for (size_t i = 0; i < vis->module_count; i++) {
        if (strcmp(vis->modules[i].name, spec) == 0 ||
            strcmp(vis->modules[i].name, lookup) == 0) {
            free(spec);
            if (!vis->modules[i].compiled_global) {
                const void *mod = compile_module_local(
                    vis,
                    vis->modules[i].source,
                    vis->modules[i].source_len,
                    vis->modules[i].name,
                    strlen(vis->modules[i].name));
                if (!mod) return NULL;
                vis->modules[i].compiled_global = v8__Global__New(isolate, mod);
                return mod;
            }
            return vis->modules[i].compiled_global;
        }
    }

    char msg[256];
    snprintf(msg, sizeof(msg), "could not resolve module '%s'", spec);
    free(spec);
    v8__Isolate__ThrowException(isolate, v8_str(isolate, msg, strlen(msg)));
    return NULL;
}

int32_t vael_v8_version(uint8_t *out_buf, size_t out_cap, size_t *out_len) {
    const char *v = v8__V8__GetVersion();
    if (!v) v = "unknown";
    return write_bytes(v, strlen(v), out_buf, out_cap, out_len);
}

static void vael_v8_host_write(const void *info) {
    void *isolate = v8__FunctionCallbackInfo__GetIsolate(info);
    if (!isolate) return;
    const void *ctx = v8__Isolate__GetCurrentContext(isolate);
    if (!ctx) return;
    int argc = v8__FunctionCallbackInfo__Length(info);
    int stream = 1;
    if (argc >= 1) {
        const void *s0 = v8__Value__ToString(v8__FunctionCallbackInfo__Get(info, 0), ctx);
        if (s0) {
            char buf[16];
            size_t proc = 0;
            size_t n = v8__String__WriteUtf8_v2(s0, isolate, buf, sizeof(buf) - 1, 0, &proc);
            buf[n < sizeof(buf) ? n : sizeof(buf) - 1] = '\0';
            if (buf[0] == '2') stream = 2;
        }
    }
    if (argc >= 2) {
        const void *s1 = v8__Value__ToString(v8__FunctionCallbackInfo__Get(info, 1), ctx);
        if (s1) {
            int utf8_len = v8__String__Utf8Length(s1, isolate);
            if (utf8_len > 0) {
                char *buf = (char *)malloc((size_t)utf8_len);
                if (buf) {
                    size_t proc = 0;
                    v8__String__WriteUtf8_v2(s1, isolate, buf, (size_t)utf8_len, 0, &proc);
                    FILE *fp = (stream == 2) ? stderr : stdout;
                    fwrite(buf, 1, (size_t)utf8_len, fp);
                    fflush(fp);
                    free(buf);
                }
            }
        }
    }
}

void *vael_v8_isolate_new(void) {
    ensure_v8_initialized();
    if (v8__Isolate__CreateParams__SIZEOF() != sizeof(V8CreateParams)) {
        return NULL;
    }

    VaelV8Isolate *vis = (VaelV8Isolate *)calloc(1, sizeof(VaelV8Isolate));
    if (!vis) return NULL;
    vis->next_script_id = 1;

    V8CreateParams params;
    memset(&params, 0, sizeof(params));
    v8__Isolate__CreateParams__CONSTRUCT(&params);
    vis->allocator = v8__ArrayBuffer__Allocator__NewDefaultAllocator();
    params.array_buffer_allocator = vis->allocator;

    vis->isolate = v8__Isolate__New(&params);
    if (!vis->isolate) {
        v8__ArrayBuffer__Allocator__DELETE(vis->allocator);
        free(vis);
        return NULL;
    }
    v8__Isolate__SetData(vis->isolate, 0, vis);

    v8__Isolate__Enter(vis->isolate);
    uintptr_t hs[8];
    v8__HandleScope__CONSTRUCT(hs, vis->isolate);
    const void *ctx = v8__Context__New(vis->isolate, NULL, NULL, NULL);
    v8__Context__Enter(ctx);
    const void *global = v8__Context__Global(ctx);
    const void *fn = v8__Function__New(ctx, vael_v8_host_write, NULL, 2, 0, 0);
    if (global && fn) {
        const void *key = v8_str(vis->isolate, "__vael_write", 12);
        v8__Object__Set(global, ctx, key, fn);
    }
    v8__Context__Exit(ctx);
    vis->context_global = v8__Global__New(vis->isolate, ctx);
    v8__HandleScope__DESTRUCT(hs);
    v8__Isolate__Exit(vis->isolate);

    return vis;
}

void vael_v8_isolate_clear_modules(void *iso_ptr) {
    VaelV8Isolate *vis = (VaelV8Isolate *)iso_ptr;
    if (!vis) return;
    for (size_t i = 0; i < vis->module_count; i++) {
        if (vis->modules[i].compiled_global) {
            v8__Global__Reset(vis->modules[i].compiled_global);
        }
        free(vis->modules[i].name);
        free(vis->modules[i].source);
    }
    vis->module_count = 0;
}

void vael_v8_isolate_free(void *iso_ptr) {
    VaelV8Isolate *vis = (VaelV8Isolate *)iso_ptr;
    if (!vis) return;
    vael_v8_isolate_clear_modules(vis);
    free(vis->modules);
    if (vis->context_global) {
        v8__Global__Reset(vis->context_global);
    }
    if (vis->isolate) {
        v8__Isolate__Dispose(vis->isolate);
    }
    if (vis->allocator) {
        v8__ArrayBuffer__Allocator__DELETE(vis->allocator);
    }
    free(vis);
}

void vael_v8_isolate_perform_microtask_checkpoint(void *iso_ptr) {
    VaelV8Isolate *vis = (VaelV8Isolate *)iso_ptr;
    if (!vis || !vis->isolate) return;
    v8__Isolate__Enter(vis->isolate);
    v8__Isolate__PerformMicrotaskCheckpoint(vis->isolate);
    v8__Isolate__Exit(vis->isolate);
}

void vael_v8_isolate_low_memory_notification(void *iso_ptr) {
    VaelV8Isolate *vis = (VaelV8Isolate *)iso_ptr;
    if (!vis || !vis->isolate) return;
    v8__Isolate__Enter(vis->isolate);
    v8__Isolate__LowMemoryNotification(vis->isolate);
    v8__Isolate__Exit(vis->isolate);
}

int32_t vael_v8_isolate_register_module(void *iso_ptr,
                                        const uint8_t *name, size_t name_len,
                                        const uint8_t *src, size_t src_len) {
    VaelV8Isolate *vis = (VaelV8Isolate *)iso_ptr;
    if (!vis || !name || name_len == 0) return VAEL_V8_ERR_INVALID;
    char *name_c = dup_cstr(name, name_len);
    char *src_c = dup_cstr(src, src_len);
    if (!name_c || !src_c) {
        free(name_c);
        free(src_c);
        return VAEL_V8_ERR_NOMEM;
    }
    for (size_t i = 0; i < vis->module_count; i++) {
        if (strcmp(vis->modules[i].name, name_c) == 0) {
            free(name_c);
            if (vis->modules[i].compiled_global) {
                v8__Global__Reset(vis->modules[i].compiled_global);
                vis->modules[i].compiled_global = NULL;
            }
            free(vis->modules[i].source);
            vis->modules[i].source = src_c;
            vis->modules[i].source_len = src_len;
            return VAEL_V8_OK;
        }
    }
    if (vis->module_count == vis->module_cap) {
        size_t next_cap = vis->module_cap == 0 ? 8 : vis->module_cap * 2;
        VaelV8ModuleEntry *next = (VaelV8ModuleEntry *)realloc(
            vis->modules, next_cap * sizeof(VaelV8ModuleEntry));
        if (!next) {
            free(name_c);
            free(src_c);
            return VAEL_V8_ERR_NOMEM;
        }
        vis->modules = next;
        vis->module_cap = next_cap;
    }
    vis->modules[vis->module_count].name = name_c;
    vis->modules[vis->module_count].source = src_c;
    vis->modules[vis->module_count].source_len = src_len;
    vis->modules[vis->module_count].compiled_global = NULL;
    vis->module_count++;
    return VAEL_V8_OK;
}

int32_t vael_v8_eval_script(void *iso_ptr,
                            const uint8_t *code, size_t code_len,
                            const uint8_t *filename, size_t filename_len,
                            uint8_t *out_buf, size_t out_cap, size_t *out_len,
                            uint32_t *out_kind,
                            uint8_t *err_buf, size_t err_cap, size_t *err_len) {
    VaelV8Isolate *vis = (VaelV8Isolate *)iso_ptr;
    if (!vis || !vis->isolate) return VAEL_V8_ERR_INVALID;

    v8__Isolate__Enter(vis->isolate);
    uintptr_t hs[8];
    v8__HandleScope__CONSTRUCT(hs, vis->isolate);
    const void *ctx = vis->context_global;
    v8__Context__Enter(ctx);

    uintptr_t tc[8];
    v8__TryCatch__CONSTRUCT(tc, vis->isolate);

    const void *src_str = v8_str(vis->isolate, (const char *)code, code_len);
    const void *name_str = v8_str(
        vis->isolate,
        filename && filename_len > 0 ? (const char *)filename : "<eval>",
        filename && filename_len > 0 ? filename_len : 6);
    uintptr_t origin_buf[16];
    memset(origin_buf, 0, sizeof(origin_buf));
    v8__ScriptOrigin__CONSTRUCT(
        origin_buf, name_str, 0, 0, false, vis->next_script_id++,
        NULL, false, false, false, NULL);

    int32_t rc = VAEL_V8_OK;
    const void *script = v8__Script__Compile(ctx, src_str, origin_buf);
    if (!script || v8__TryCatch__HasCaught(tc)) {
        format_try_catch(vis->isolate, ctx, tc, err_buf, err_cap, err_len);
        rc = VAEL_V8_ERR_EXCEPTION;
    } else {
        const void *val = v8__Script__Run(script, ctx);
        v8__Isolate__PerformMicrotaskCheckpoint(vis->isolate);
        if (!val || v8__TryCatch__HasCaught(tc)) {
            format_try_catch(vis->isolate, ctx, tc, err_buf, err_cap, err_len);
            rc = VAEL_V8_ERR_EXCEPTION;
        } else {
            if (out_kind) *out_kind = v8_value_kind(val);
            const void *str_val = v8__Value__ToString(val, ctx);
            if (!str_val || v8__TryCatch__HasCaught(tc)) {
                format_try_catch(vis->isolate, ctx, tc, err_buf, err_cap, err_len);
                rc = VAEL_V8_ERR_EXCEPTION;
            } else {
                rc = v8_string_to_buf(vis->isolate, str_val, out_buf, out_cap, out_len);
            }
        }
    }

    v8__TryCatch__DESTRUCT(tc);
    v8__Context__Exit(ctx);
    v8__HandleScope__DESTRUCT(hs);
    v8__Isolate__Exit(vis->isolate);
    return rc;
}

int32_t vael_v8_eval_json(void *iso_ptr,
                          const uint8_t *code, size_t code_len,
                          const uint8_t *filename, size_t filename_len,
                          uint8_t *out_buf, size_t out_cap, size_t *out_len,
                          uint8_t *err_buf, size_t err_cap, size_t *err_len) {
    VaelV8Isolate *vis = (VaelV8Isolate *)iso_ptr;
    if (!vis || !vis->isolate) return VAEL_V8_ERR_INVALID;

    v8__Isolate__Enter(vis->isolate);
    uintptr_t hs[8];
    v8__HandleScope__CONSTRUCT(hs, vis->isolate);
    const void *ctx = vis->context_global;
    v8__Context__Enter(ctx);

    uintptr_t tc[8];
    v8__TryCatch__CONSTRUCT(tc, vis->isolate);

    const void *src_str = v8_str(vis->isolate, (const char *)code, code_len);
    const void *name_str = v8_str(
        vis->isolate,
        filename && filename_len > 0 ? (const char *)filename : "<eval>",
        filename && filename_len > 0 ? filename_len : 6);
    uintptr_t origin_buf[16];
    memset(origin_buf, 0, sizeof(origin_buf));
    v8__ScriptOrigin__CONSTRUCT(
        origin_buf, name_str, 0, 0, false, vis->next_script_id++,
        NULL, false, false, false, NULL);

    int32_t rc = VAEL_V8_OK;
    const void *script = v8__Script__Compile(ctx, src_str, origin_buf);
    if (!script || v8__TryCatch__HasCaught(tc)) {
        format_try_catch(vis->isolate, ctx, tc, err_buf, err_cap, err_len);
        rc = VAEL_V8_ERR_EXCEPTION;
    } else {
        const void *val = v8__Script__Run(script, ctx);
        v8__Isolate__PerformMicrotaskCheckpoint(vis->isolate);
        if (!val || v8__TryCatch__HasCaught(tc)) {
            format_try_catch(vis->isolate, ctx, tc, err_buf, err_cap, err_len);
            rc = VAEL_V8_ERR_EXCEPTION;
        } else {
            const void *json_str = v8__JSON__Stringify(ctx, val);
            if (v8__TryCatch__HasCaught(tc)) {
                format_try_catch(vis->isolate, ctx, tc, err_buf, err_cap, err_len);
                rc = VAEL_V8_ERR_EXCEPTION;
            } else if (!json_str) {
                rc = write_bytes("undefined", 9, out_buf, out_cap, out_len);
            } else {
                rc = v8_string_to_buf(vis->isolate, json_str, out_buf, out_cap, out_len);
            }
        }
    }

    v8__TryCatch__DESTRUCT(tc);
    v8__Context__Exit(ctx);
    v8__HandleScope__DESTRUCT(hs);
    v8__Isolate__Exit(vis->isolate);
    return rc;
}

int32_t vael_v8_eval_module(void *iso_ptr,
                            const uint8_t *code, size_t code_len,
                            const uint8_t *filename, size_t filename_len,
                            uint8_t *out_buf, size_t out_cap, size_t *out_len,
                            uint8_t *err_buf, size_t err_cap, size_t *err_len) {
    VaelV8Isolate *vis = (VaelV8Isolate *)iso_ptr;
    if (!vis || !vis->isolate) return VAEL_V8_ERR_INVALID;

    v8__Isolate__Enter(vis->isolate);
    uintptr_t hs[8];
    v8__HandleScope__CONSTRUCT(hs, vis->isolate);
    const void *ctx = vis->context_global;
    v8__Context__Enter(ctx);

    uintptr_t tc[8];
    v8__TryCatch__CONSTRUCT(tc, vis->isolate);

    const char *fname = filename && filename_len > 0 ? (const char *)filename : "<module>";
    size_t flen = filename && filename_len > 0 ? filename_len : 8;

    int32_t rc = VAEL_V8_OK;
    const void *mod = compile_module_local(vis, (const char *)code, code_len, fname, flen);
    if (!mod || v8__TryCatch__HasCaught(tc)) {
        format_try_catch(vis->isolate, ctx, tc, err_buf, err_cap, err_len);
        rc = VAEL_V8_ERR_EXCEPTION;
    } else {
        int inst = v8__Module__InstantiateModule(mod, ctx, vael_v8_resolve_module, NULL);
        if (inst != V8_MAYBE_TRUE || v8__TryCatch__HasCaught(tc)) {
            format_try_catch(vis->isolate, ctx, tc, err_buf, err_cap, err_len);
            rc = VAEL_V8_ERR_EXCEPTION;
        } else {
            const void *eval_val = v8__Module__Evaluate(mod, ctx);
            v8__Isolate__PerformMicrotaskCheckpoint(vis->isolate);
            if (!eval_val || v8__TryCatch__HasCaught(tc)) {
                format_try_catch(vis->isolate, ctx, tc, err_buf, err_cap, err_len);
                rc = VAEL_V8_ERR_EXCEPTION;
            } else if (v8__Value__IsPromise(eval_val)) {
                int st = v8__Promise__State(eval_val);
                if (st == V8_PROMISE_REJECTED) {
                    const void *reason = v8__Promise__Result(eval_val);
                    format_v8_value_err(vis->isolate, ctx, reason, err_buf, err_cap, err_len);
                    rc = VAEL_V8_ERR_EXCEPTION;
                } else if (st == V8_PROMISE_PENDING) {
                    write_err_cstr("top-level await promise remained pending", err_buf, err_cap, err_len);
                    rc = VAEL_V8_ERR_PENDING;
                } else {
                    const void *ns = v8__Module__GetModuleNamespace(mod);
                    const void *json_str = ns ? v8__JSON__Stringify(ctx, ns) : NULL;
                    if (v8__TryCatch__HasCaught(tc)) {
                        format_try_catch(vis->isolate, ctx, tc, err_buf, err_cap, err_len);
                        rc = VAEL_V8_ERR_EXCEPTION;
                    } else if (!json_str) {
                        rc = write_bytes("{}", 2, out_buf, out_cap, out_len);
                    } else {
                        rc = v8_string_to_buf(vis->isolate, json_str, out_buf, out_cap, out_len);
                    }
                }
            } else {
                const void *ns = v8__Module__GetModuleNamespace(mod);
                const void *json_str = ns ? v8__JSON__Stringify(ctx, ns) : NULL;
                if (!json_str) {
                    rc = write_bytes("{}", 2, out_buf, out_cap, out_len);
                } else {
                    rc = v8_string_to_buf(vis->isolate, json_str, out_buf, out_cap, out_len);
                }
            }
        }
    }

    v8__TryCatch__DESTRUCT(tc);
    v8__Context__Exit(ctx);
    v8__HandleScope__DESTRUCT(hs);
    v8__Isolate__Exit(vis->isolate);
    return rc;
}

int32_t vael_v8_get_global_str(void *iso_ptr,
                               const uint8_t *name, size_t name_len,
                               uint8_t *out_buf, size_t out_cap, size_t *out_len,
                               uint32_t *out_kind,
                               uint8_t *err_buf, size_t err_cap, size_t *err_len) {
    VaelV8Isolate *vis = (VaelV8Isolate *)iso_ptr;
    if (!vis || !vis->isolate || !name || name_len == 0) return VAEL_V8_ERR_INVALID;

    v8__Isolate__Enter(vis->isolate);
    uintptr_t hs[8];
    v8__HandleScope__CONSTRUCT(hs, vis->isolate);
    const void *ctx = vis->context_global;
    v8__Context__Enter(ctx);

    uintptr_t tc[8];
    v8__TryCatch__CONSTRUCT(tc, vis->isolate);

    const void *global = v8__Context__Global(ctx);
    const void *key = v8_str(vis->isolate, (const char *)name, name_len);
    const void *val = v8__Object__Get(global, ctx, key);
    int32_t rc = VAEL_V8_OK;
    if (!val || v8__TryCatch__HasCaught(tc)) {
        format_try_catch(vis->isolate, ctx, tc, err_buf, err_cap, err_len);
        rc = VAEL_V8_ERR_EXCEPTION;
    } else {
        if (out_kind) *out_kind = v8_value_kind(val);
        const void *str_val = v8__Value__ToString(val, ctx);
        if (!str_val || v8__TryCatch__HasCaught(tc)) {
            format_try_catch(vis->isolate, ctx, tc, err_buf, err_cap, err_len);
            rc = VAEL_V8_ERR_EXCEPTION;
        } else {
            rc = v8_string_to_buf(vis->isolate, str_val, out_buf, out_cap, out_len);
        }
    }

    v8__TryCatch__DESTRUCT(tc);
    v8__Context__Exit(ctx);
    v8__HandleScope__DESTRUCT(hs);
    v8__Isolate__Exit(vis->isolate);
    return rc;
}

int32_t vael_v8_set_global_str(void *iso_ptr,
                               const uint8_t *name, size_t name_len,
                               const uint8_t *val, size_t val_len,
                               uint8_t *err_buf, size_t err_cap, size_t *err_len) {
    VaelV8Isolate *vis = (VaelV8Isolate *)iso_ptr;
    if (!vis || !vis->isolate || !name || name_len == 0) return VAEL_V8_ERR_INVALID;

    v8__Isolate__Enter(vis->isolate);
    uintptr_t hs[8];
    v8__HandleScope__CONSTRUCT(hs, vis->isolate);
    const void *ctx = vis->context_global;
    v8__Context__Enter(ctx);

    uintptr_t tc[8];
    v8__TryCatch__CONSTRUCT(tc, vis->isolate);

    const void *global = v8__Context__Global(ctx);
    const void *key = v8_str(vis->isolate, (const char *)name, name_len);
    const void *v = v8_str(vis->isolate, val ? (const char *)val : "", val_len);
    int r = v8__Object__Set(global, ctx, key, v);
    int32_t rc = VAEL_V8_OK;
    if (r != V8_MAYBE_TRUE || v8__TryCatch__HasCaught(tc)) {
        format_try_catch(vis->isolate, ctx, tc, err_buf, err_cap, err_len);
        rc = VAEL_V8_ERR_EXCEPTION;
    }

    v8__TryCatch__DESTRUCT(tc);
    v8__Context__Exit(ctx);
    v8__HandleScope__DESTRUCT(hs);
    v8__Isolate__Exit(vis->isolate);
    return rc;
}

int32_t vael_v8_set_global_f64(void *iso_ptr,
                               const uint8_t *name, size_t name_len,
                               double val,
                               uint8_t *err_buf, size_t err_cap, size_t *err_len) {
    VaelV8Isolate *vis = (VaelV8Isolate *)iso_ptr;
    if (!vis || !vis->isolate || !name || name_len == 0) return VAEL_V8_ERR_INVALID;

    v8__Isolate__Enter(vis->isolate);
    uintptr_t hs[8];
    v8__HandleScope__CONSTRUCT(hs, vis->isolate);
    const void *ctx = vis->context_global;
    v8__Context__Enter(ctx);

    uintptr_t tc[8];
    v8__TryCatch__CONSTRUCT(tc, vis->isolate);

    const void *global = v8__Context__Global(ctx);
    const void *key = v8_str(vis->isolate, (const char *)name, name_len);
    const void *v = v8__Number__New(vis->isolate, val);
    int r = v8__Object__Set(global, ctx, key, v);
    int32_t rc = VAEL_V8_OK;
    if (r != V8_MAYBE_TRUE || v8__TryCatch__HasCaught(tc)) {
        format_try_catch(vis->isolate, ctx, tc, err_buf, err_cap, err_len);
        rc = VAEL_V8_ERR_EXCEPTION;
    }

    v8__TryCatch__DESTRUCT(tc);
    v8__Context__Exit(ctx);
    v8__HandleScope__DESTRUCT(hs);
    v8__Isolate__Exit(vis->isolate);
    return rc;
}

int32_t vael_v8_set_global_bool(void *iso_ptr,
                                const uint8_t *name, size_t name_len,
                                uint32_t val,
                                uint8_t *err_buf, size_t err_cap, size_t *err_len) {
    VaelV8Isolate *vis = (VaelV8Isolate *)iso_ptr;
    if (!vis || !vis->isolate || !name || name_len == 0) return VAEL_V8_ERR_INVALID;

    v8__Isolate__Enter(vis->isolate);
    uintptr_t hs[8];
    v8__HandleScope__CONSTRUCT(hs, vis->isolate);
    const void *ctx = vis->context_global;
    v8__Context__Enter(ctx);

    uintptr_t tc[8];
    v8__TryCatch__CONSTRUCT(tc, vis->isolate);

    const void *global = v8__Context__Global(ctx);
    const void *key = v8_str(vis->isolate, (const char *)name, name_len);
    const void *v = v8__Boolean__New(vis->isolate, val != 0);
    int r = v8__Object__Set(global, ctx, key, v);
    int32_t rc = VAEL_V8_OK;
    if (r != V8_MAYBE_TRUE || v8__TryCatch__HasCaught(tc)) {
        format_try_catch(vis->isolate, ctx, tc, err_buf, err_cap, err_len);
        rc = VAEL_V8_ERR_EXCEPTION;
    }

    v8__TryCatch__DESTRUCT(tc);
    v8__Context__Exit(ctx);
    v8__HandleScope__DESTRUCT(hs);
    v8__Isolate__Exit(vis->isolate);
    return rc;
}

int32_t vael_v8_set_global_json(void *iso_ptr,
                                const uint8_t *name, size_t name_len,
                                const uint8_t *json, size_t json_len,
                                uint8_t *err_buf, size_t err_cap, size_t *err_len) {
    VaelV8Isolate *vis = (VaelV8Isolate *)iso_ptr;
    if (!vis || !vis->isolate || !name || name_len == 0 || !json) return VAEL_V8_ERR_INVALID;

    v8__Isolate__Enter(vis->isolate);
    uintptr_t hs[8];
    v8__HandleScope__CONSTRUCT(hs, vis->isolate);
    const void *ctx = vis->context_global;
    v8__Context__Enter(ctx);

    uintptr_t tc[8];
    v8__TryCatch__CONSTRUCT(tc, vis->isolate);

    const void *json_str = v8_str(vis->isolate, (const char *)json, json_len);
    const void *parsed = v8__JSON__Parse(ctx, json_str);
    int32_t rc = VAEL_V8_OK;
    if (!parsed || v8__TryCatch__HasCaught(tc)) {
        format_try_catch(vis->isolate, ctx, tc, err_buf, err_cap, err_len);
        rc = VAEL_V8_ERR_EXCEPTION;
    } else {
        const void *global = v8__Context__Global(ctx);
        const void *key = v8_str(vis->isolate, (const char *)name, name_len);
        int r = v8__Object__Set(global, ctx, key, parsed);
        if (r != V8_MAYBE_TRUE || v8__TryCatch__HasCaught(tc)) {
            format_try_catch(vis->isolate, ctx, tc, err_buf, err_cap, err_len);
            rc = VAEL_V8_ERR_EXCEPTION;
        }
    }

    v8__TryCatch__DESTRUCT(tc);
    v8__Context__Exit(ctx);
    v8__HandleScope__DESTRUCT(hs);
    v8__Isolate__Exit(vis->isolate);
    return rc;
}
