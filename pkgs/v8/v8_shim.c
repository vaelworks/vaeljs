#include <stdbool.h>
#include <stdint.h>
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#if defined(_WIN32)
#include <windows.h>
#include <direct.h>
#else
#include <pthread.h>
#include <unistd.h>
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
extern bool v8__Platform__PumpMessageLoop(void *platform, void *isolate, bool wait_for_work);
extern void v8__Isolate__EnqueueMicrotask(void *isolate, const void *function);
extern const void *v8__Exception__Error(const void *message);
extern const void *v8__Exception__TypeError(const void *message);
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
extern int v8__Module__GetStatus(const void *self);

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

/* Drain platform foreground tasks (which deliver FinalizationRegistry
 * cleanup callbacks) interleaved with microtask checkpoints. The caller
 * must have the isolate entered. Bounded to avoid starving the embedder
 * or looping forever on continuously rescheduling tasks. */
static void vael_v8_pump_tasks(void *isolate) {
    if (!isolate) return;
    if (!g_v8_platform) {
        v8__Isolate__PerformMicrotaskCheckpoint(isolate);
        return;
    }
    for (int i = 0; i < 64; i++) {
        bool did_work = v8__Platform__PumpMessageLoop(g_v8_platform, isolate, false);
        v8__Isolate__PerformMicrotaskCheckpoint(isolate);
        if (!did_work) break;
    }
}

/* Pump only platform foreground tasks (no microtask checkpoint). Used at
 * host-callback boundaries, where running promise microtasks early would
 * disturb JS ordering, but platform tasks such as FinalizationRegistry
 * cleanup callbacks must be delivered by the embedder or they starve
 * until the next top-level drain point. */
static void vael_v8_pump_platform_tasks(void *isolate) {
    if (!isolate || !g_v8_platform) return;
    for (int i = 0; i < 64; i++) {
        if (!v8__Platform__PumpMessageLoop(g_v8_platform, isolate, false)) break;
    }
}

typedef struct VaelV8ModuleEntry {
    char *name;
    char *source;
    size_t source_len;
    const void *compiled_global; /* v8::Global<v8::Module> pointer */
} VaelV8ModuleEntry;

extern int v8__Module__ScriptId(const void *self);

typedef struct VaelV8ScriptIdEntry {
    int script_id;
    char *url;
} VaelV8ScriptIdEntry;

typedef struct VaelV8Isolate {
    void *isolate;
    void *allocator;
    const void *context_global; /* v8::Global<v8::Context> pointer */
    VaelV8ModuleEntry *modules;
    size_t module_count;
    size_t module_cap;
    int next_script_id;
    int root_mod_script_id;
    const char *root_mod_name;
    size_t root_mod_name_len;
    VaelV8ScriptIdEntry *script_id_urls;
    size_t script_id_url_count;
    size_t script_id_url_cap;
    struct VaelV8CbData *cb_data_head; /* intrusive list of host-callback data */
} VaelV8Isolate;

typedef int32_t (*VaelV8HostCallback)(uint64_t callback_id, void *call_info);

typedef struct VaelV8CbData {
    uint64_t callback_id;
    VaelV8HostCallback cb;
    VaelV8Isolate *vis;
    struct VaelV8CbData *next;
} VaelV8CbData;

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

static bool vael_is_scheme_char(char c, bool first) {
    if ((c >= 'A' && c <= 'Z') || (c >= 'a' && c <= 'z')) return true;
    if (first) return false;
    return (c >= '0' && c <= '9') || c == '+' || c == '-' || c == '.';
}

/* Build a file:// URL from a filesystem path, percent-encoding bytes that
 * cannot appear verbatim in a URL path ('#', '?', '%', ' ', and control
 * bytes < 0x20 / 0x7f). On _WIN32 backslashes become '/'; on POSIX a
 * backslash is percent-encoded ('%5C') so filenames containing '\'
 * round-trip cleanly through URL parsers. Caller owns the returned string. */
static char *vael_v8_file_url_dup(const char *path) {
    static const char hex[] = "0123456789ABCDEF";
    size_t plen = strlen(path);
    char *url = (char *)malloc(plen * 3 + 8);
    if (!url) return NULL;
    memcpy(url, "file://", 7);
    size_t at = 7;
    for (size_t i = 0; i < plen; i++) {
        unsigned char c = (unsigned char)path[i];
#if defined(_WIN32)
        if (c == '\\') {
            url[at++] = '/';
            continue;
        }
#else
        if (c == '\\') {
            url[at++] = '%';
            url[at++] = hex[(c >> 4) & 0xf];
            url[at++] = hex[c & 0xf];
            continue;
        }
#endif
        if (c == '#' || c == '?' || c == '%' || c == ' ' || c < 0x20 || c == 0x7f) {
            url[at++] = '%';
            url[at++] = hex[(c >> 4) & 0xf];
            url[at++] = hex[c & 0xf];
        } else {
            url[at++] = (char)c;
        }
    }
    url[at] = '\0';
    return url;
}

/* Normalized import.meta.url for a module name: filesystem paths become
 * file:// URLs (relative paths resolved against the cwd); '<...>'
 * placeholder names and strings that already carry a URI scheme are
 * returned unchanged. Caller owns the returned string. */
static char *vael_v8_module_url_dup(const char *name, size_t name_len) {
    char *copy = dup_cstr((const uint8_t *)(name ? name : ""), name_len);
    if (!copy) return NULL;
    if (name_len == 0 || copy[0] == '<') return copy;
    bool is_windows_drive = name_len >= 3 && copy[1] == ':' &&
        (copy[2] == '/' || copy[2] == '\\');
    if (!is_windows_drive) {
        for (size_t i = 0; i < name_len; i++) {
            char c = copy[i];
            if (c == ':') {
                if (i > 0) return copy;
                break;
            }
            if (c == '/' || c == '\\') break;
            if (!vael_is_scheme_char(c, i == 0)) break;
        }
    }
#if defined(_WIN32)
    bool is_abs = copy[0] == '/' || copy[0] == '\\' || is_windows_drive;
#else
    /* On POSIX '\' is a plain filename byte, not a separator: a leading
     * '\' does not make a path absolute, so relative paths such as
     * "\rel/mod.mjs" resolve against getcwd() below (with '\'
     * percent-encoded by vael_v8_file_url_dup). */
    bool is_abs = copy[0] == '/' || is_windows_drive;
#endif
    /* A bare name with no path separator (e.g. an in-memory module
     * registered as "dyn_mod.mjs") is not a filesystem path: keep it
     * verbatim as its import.meta.url. Real relative paths (containing
     * a separator) are resolved against the cwd below. */
    if (!is_abs && !strchr(copy, '/') && !strchr(copy, '\\')) return copy;
    char cwd_buf[4096];
    if (!is_abs) {
#if defined(_WIN32)
        if (!_getcwd(cwd_buf, (int)sizeof(cwd_buf))) return copy;
#else
        if (!getcwd(cwd_buf, sizeof(cwd_buf))) return copy;
#endif
        size_t cwd_len = strlen(cwd_buf);
        bool cwd_slash = cwd_len > 0 && (cwd_buf[cwd_len - 1] == '/' || cwd_buf[cwd_len - 1] == '\\');
        size_t path_len = cwd_len + (cwd_slash ? 0 : 1) + name_len;
        char *joined = (char *)malloc(path_len + 1);
        if (!joined) return copy;
        memcpy(joined, cwd_buf, cwd_len);
        size_t at = cwd_len;
        if (!cwd_slash) joined[at++] = '/';
        memcpy(joined + at, copy, name_len + 1);
        free(copy);
        char *url = vael_v8_file_url_dup(joined);
        free(joined);
        return url;
    }
    {
        char *url = vael_v8_file_url_dup(copy);
        if (!url) return copy;
        free(copy);
        return url;
    }
}

static void vael_v8_record_script_id_url(VaelV8Isolate *vis, int script_id,
                                          const char *name, size_t name_len) {
    if (!vis || script_id < 0 || !name) return;
    char *url = vael_v8_module_url_dup(name, name_len);
    if (!url) return;
    for (size_t i = 0; i < vis->script_id_url_count; i++) {
        if (vis->script_id_urls[i].script_id == script_id) {
            free(vis->script_id_urls[i].url);
            vis->script_id_urls[i].url = url;
            return;
        }
    }
    if (vis->script_id_url_count == vis->script_id_url_cap) {
        size_t next_cap = vis->script_id_url_cap == 0 ? 16 : vis->script_id_url_cap * 2;
        VaelV8ScriptIdEntry *next = (VaelV8ScriptIdEntry *)realloc(
            vis->script_id_urls, next_cap * sizeof(VaelV8ScriptIdEntry));
        if (!next) { free(url); return; }
        vis->script_id_urls = next;
        vis->script_id_url_cap = next_cap;
    }
    vis->script_id_urls[vis->script_id_url_count].script_id = script_id;
    vis->script_id_urls[vis->script_id_url_count].url = url;
    vis->script_id_url_count++;
}

static const char *vael_v8_lookup_script_id_url(VaelV8Isolate *vis, int script_id) {
    if (!vis) return NULL;
    for (size_t i = 0; i < vis->script_id_url_count; i++) {
        if (vis->script_id_urls[i].script_id == script_id) {
            return vis->script_id_urls[i].url;
        }
    }
    return NULL;
}

static void vael_v8_clear_script_id_urls(VaelV8Isolate *vis) {
    if (!vis) return;
    for (size_t i = 0; i < vis->script_id_url_count; i++) {
        free(vis->script_id_urls[i].url);
        vis->script_id_urls[i].url = NULL;
    }
    vis->script_id_url_count = 0;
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
    if (mod) {
        vael_v8_record_script_id_url(vis, v8__Module__ScriptId(mod), name, name_len);
    }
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

/* Native queueMicrotask: enqueue directly on V8's microtask queue.
 * The JS fallback installed by the web-globals bootstrap
 * (`Promise.resolve().then(fn)`) performs a `then` property lookup, so
 * guest code that poisons Promise.prototype.then silently drops every
 * queued microtask (breaking e.g. net.connect's completion) on V8,
 * where no native queueMicrotask exists. Lite engines provide one
 * natively, which is why this only diverged on V8. */
static void vael_v8_queue_microtask(const void *info) {
    void *isolate = v8__FunctionCallbackInfo__GetIsolate(info);
    if (!isolate) return;
    const void *fn = NULL;
    if (v8__FunctionCallbackInfo__Length(info) >= 1) {
        fn = v8__FunctionCallbackInfo__Get(info, 0);
    }
    if (!fn || !v8__Value__IsFunction(fn)) {
        const char *msg = "Failed to execute 'queueMicrotask': callback is not a function";
        v8__Isolate__ThrowException(isolate, v8__Exception__TypeError(v8_str(isolate, msg, strlen(msg))));
        return;
    }
    v8__Isolate__EnqueueMicrotask(isolate, fn);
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
    const void *qm_fn = v8__Function__New(ctx, vael_v8_queue_microtask, NULL, 1, 0, 0);
    if (global && qm_fn) {
        const void *key = v8_str(vis->isolate, "queueMicrotask", 14);
        v8__Object__Set(global, ctx, key, qm_fn);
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
    vael_v8_clear_script_id_urls(vis);
}

void vael_v8_isolate_free(void *iso_ptr) {
    VaelV8Isolate *vis = (VaelV8Isolate *)iso_ptr;
    if (!vis) return;
    vael_v8_isolate_clear_modules(vis);
    free(vis->modules);
    free(vis->script_id_urls);
    if (vis->context_global) {
        v8__Global__Reset(vis->context_global);
    }
    if (vis->isolate) {
        v8__Isolate__Dispose(vis->isolate);
    }
    if (vis->allocator) {
        v8__ArrayBuffer__Allocator__DELETE(vis->allocator);
    }
    /* Host-callback data may be referenced by JS functions (via their
     * External) until the isolate is disposed; free it only now. */
    {
        struct VaelV8CbData *cbd = vis->cb_data_head;
        while (cbd) {
            struct VaelV8CbData *next = cbd->next;
            free(cbd);
            cbd = next;
        }
        vis->cb_data_head = NULL;
    }
    free(vis);
}

void vael_v8_isolate_perform_microtask_checkpoint(void *iso_ptr) {
    VaelV8Isolate *vis = (VaelV8Isolate *)iso_ptr;
    if (!vis || !vis->isolate) return;
    v8__Isolate__Enter(vis->isolate);
    vael_v8_pump_tasks(vis->isolate);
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
        vael_v8_pump_tasks(vis->isolate);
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
        vael_v8_pump_tasks(vis->isolate);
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
        vis->root_mod_script_id = v8__Module__ScriptId(mod);
        vis->root_mod_name = fname;
        vis->root_mod_name_len = flen;
        vael_v8_record_script_id_url(vis, vis->root_mod_script_id, fname, flen);
        int inst = v8__Module__InstantiateModule(mod, ctx, vael_v8_resolve_module, NULL);
        if (inst != V8_MAYBE_TRUE || v8__TryCatch__HasCaught(tc)) {
            format_try_catch(vis->isolate, ctx, tc, err_buf, err_cap, err_len);
            rc = VAEL_V8_ERR_EXCEPTION;
        } else {
            const void *eval_val = v8__Module__Evaluate(mod, ctx);
            vael_v8_pump_tasks(vis->isolate);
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

/* --- Typed Value handle & host callback bridge --- */

typedef struct V8MaybeDouble {
    bool has_value;
    double value;
} V8MaybeDouble;

extern const void *v8__Undefined(void *isolate);
extern const void *v8__Null(void *isolate);
extern const void *v8__Object__New(void *isolate);
extern const void *v8__Object__GetIndex(const void *self, const void *context, uint32_t index);
extern int v8__Object__SetIndex(const void *self, const void *context, uint32_t index, const void *value);
extern const void *v8__Array__New(void *isolate, int length);
extern uint32_t v8__Array__Length(const void *self);
extern const void *v8__Function__Call(const void *self, const void *context, const void *recv, int argc, const void *const argv[]);
extern bool v8__Value__BooleanValue(const void *self, void *isolate);
extern void v8__Value__NumberValue(const void *self, const void *context, V8MaybeDouble *out);
extern const void *v8__External__New(void *isolate, void *value);
extern void *v8__External__Value(const void *self);
extern const void *v8__FunctionCallbackInfo__Data(const void *info);
extern uintptr_t *v8__FunctionCallbackInfo__GetReturnValue(const void *info);
extern void v8__ReturnValue__Value__Set(uintptr_t **rv, const void *val);
extern const void *v8__Exception__Error(const void *message);
extern const void *v8__ArrayBuffer__New__with_byte_length(void *isolate, size_t byte_length);
extern const void *v8__Uint8Array__New(const void *buf, size_t byte_offset, size_t length);
extern void *v8__ArrayBuffer__Data(const void *self);
extern size_t v8__ArrayBuffer__ByteLength(const void *self);
extern bool v8__ArrayBuffer__WasDetached(const void *self);
extern const void *v8__ArrayBufferView__Buffer(const void *self);
extern size_t v8__ArrayBufferView__ByteOffset(const void *self);
extern size_t v8__ArrayBufferView__ByteLength(const void *self);
extern bool v8__Value__IsArrayBufferView(const void *self);
extern bool v8__Value__IsArrayBuffer(const void *self);
extern bool v8__Value__IsArray(const void *self);

typedef struct VaelV8Val {
    VaelV8Isolate *vis;
    const void *global;
} VaelV8Val;


typedef struct VaelV8CallInfo {
    VaelV8Isolate *vis;
    const void *ctx;
    const void *fn_info;
    const void *ret_global;
    int has_err;
    char err_msg[512];
} VaelV8CallInfo;

typedef struct VaelV8Scope {
    VaelV8Isolate *vis;
    bool entered_iso;
    uintptr_t hs[8];
    const void *ctx;
    bool entered_ctx;
} VaelV8Scope;

static void v8_scope_enter(VaelV8Scope *sc, VaelV8Isolate *vis) {
    sc->vis = vis;
    sc->entered_iso = (v8__Isolate__GetCurrent() != vis->isolate);
    if (sc->entered_iso) {
        v8__Isolate__Enter(vis->isolate);
    }
    v8__HandleScope__CONSTRUCT(sc->hs, vis->isolate);
    sc->ctx = vis->context_global;
    sc->entered_ctx = sc->entered_iso;
    if (sc->entered_ctx) {
        v8__Context__Enter(sc->ctx);
    }
}

static void v8_scope_leave(VaelV8Scope *sc) {
    if (sc->entered_ctx) {
        v8__Context__Exit(sc->ctx);
    }
    v8__HandleScope__DESTRUCT(sc->hs);
    if (sc->entered_iso) {
        v8__Isolate__Exit(sc->vis->isolate);
    }
}

static void *box_v8_val(VaelV8Isolate *vis, const void *local_val) {
    if (!local_val) return NULL;
    VaelV8Val *box = (VaelV8Val *)malloc(sizeof(VaelV8Val));
    if (!box) return NULL;
    box->vis = vis;
    box->global = v8__Global__New(vis->isolate, local_val);
    return box;
}

void vael_v8_val_free(void *val_ptr) {
    VaelV8Val *box = (VaelV8Val *)val_ptr;
    if (!box) return;
    if (box->global) {
        v8__Global__Reset(box->global);
    }
    free(box);
}

void *vael_v8_val_undefined(void *iso_ptr) {
    VaelV8Isolate *vis = (VaelV8Isolate *)iso_ptr;
    if (!vis) return NULL;
    VaelV8Scope sc;
    v8_scope_enter(&sc, vis);
    void *res = box_v8_val(vis, v8__Undefined(vis->isolate));
    v8_scope_leave(&sc);
    return res;
}

void *vael_v8_val_null(void *iso_ptr) {
    VaelV8Isolate *vis = (VaelV8Isolate *)iso_ptr;
    if (!vis) return NULL;
    VaelV8Scope sc;
    v8_scope_enter(&sc, vis);
    void *res = box_v8_val(vis, v8__Null(vis->isolate));
    v8_scope_leave(&sc);
    return res;
}

void *vael_v8_val_bool(void *iso_ptr, uint32_t b) {
    VaelV8Isolate *vis = (VaelV8Isolate *)iso_ptr;
    if (!vis) return NULL;
    VaelV8Scope sc;
    v8_scope_enter(&sc, vis);
    void *res = box_v8_val(vis, v8__Boolean__New(vis->isolate, b != 0));
    v8_scope_leave(&sc);
    return res;
}

void *vael_v8_val_f64(void *iso_ptr, double n) {
    VaelV8Isolate *vis = (VaelV8Isolate *)iso_ptr;
    if (!vis) return NULL;
    VaelV8Scope sc;
    v8_scope_enter(&sc, vis);
    void *res = box_v8_val(vis, v8__Number__New(vis->isolate, n));
    v8_scope_leave(&sc);
    return res;
}

void *vael_v8_val_str(void *iso_ptr, const uint8_t *s, size_t len) {
    VaelV8Isolate *vis = (VaelV8Isolate *)iso_ptr;
    if (!vis) return NULL;
    VaelV8Scope sc;
    v8_scope_enter(&sc, vis);
    void *res = box_v8_val(vis, v8_str(vis->isolate, s ? (const char *)s : "", len));
    v8_scope_leave(&sc);
    return res;
}

void *vael_v8_val_object(void *iso_ptr) {
    VaelV8Isolate *vis = (VaelV8Isolate *)iso_ptr;
    if (!vis) return NULL;
    VaelV8Scope sc;
    v8_scope_enter(&sc, vis);
    void *res = box_v8_val(vis, v8__Object__New(vis->isolate));
    v8_scope_leave(&sc);
    return res;
}

void *vael_v8_val_array(void *iso_ptr) {
    VaelV8Isolate *vis = (VaelV8Isolate *)iso_ptr;
    if (!vis) return NULL;
    VaelV8Scope sc;
    v8_scope_enter(&sc, vis);
    void *res = box_v8_val(vis, v8__Array__New(vis->isolate, 0));
    v8_scope_leave(&sc);
    return res;
}

void *vael_v8_val_uint8_array(void *iso_ptr, const uint8_t *data, size_t len) {
    VaelV8Isolate *vis = (VaelV8Isolate *)iso_ptr;
    if (!vis) return NULL;
    VaelV8Scope sc;
    v8_scope_enter(&sc, vis);
    const void *ab = v8__ArrayBuffer__New__with_byte_length(vis->isolate, len);
    void *res = NULL;
    if (ab) {
        if (len > 0 && data) {
            void *dst = v8__ArrayBuffer__Data(ab);
            if (dst) memcpy(dst, data, len);
        }
        const void *u8a = v8__Uint8Array__New(ab, 0, len);
        res = box_v8_val(vis, u8a);
    }
    v8_scope_leave(&sc);
    return res;
}

void *vael_v8_eval_value(void *iso_ptr,
                         const uint8_t *code, size_t code_len,
                         const uint8_t *filename, size_t filename_len,
                         uint8_t *err_buf, size_t err_cap, size_t *err_len) {
    VaelV8Isolate *vis = (VaelV8Isolate *)iso_ptr;
    if (!vis) return NULL;
    VaelV8Scope sc;
    v8_scope_enter(&sc, vis);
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

    void *res = NULL;
    const void *script = v8__Script__Compile(sc.ctx, src_str, origin_buf);
    if (!script || v8__TryCatch__HasCaught(tc)) {
        format_try_catch(vis->isolate, sc.ctx, tc, err_buf, err_cap, err_len);
    } else {
        const void *val = v8__Script__Run(script, sc.ctx);
        vael_v8_pump_tasks(vis->isolate);
        if (!val || v8__TryCatch__HasCaught(tc)) {
            format_try_catch(vis->isolate, sc.ctx, tc, err_buf, err_cap, err_len);
        } else {
            res = box_v8_val(vis, val);
        }
    }

    v8__TryCatch__DESTRUCT(tc);
    v8_scope_leave(&sc);
    return res;
}

uint32_t vael_v8_val_kind(void *val_ptr) {
    VaelV8Val *box = (VaelV8Val *)val_ptr;
    if (!box || !box->global) return VAEL_V8_KIND_UNDEFINED;
    VaelV8Scope sc;
    v8_scope_enter(&sc, box->vis);
    uint32_t k = v8_value_kind(box->global);
    v8_scope_leave(&sc);
    return k;
}

int32_t vael_v8_val_as_bool(void *val_ptr, uint32_t *out) {
    VaelV8Val *box = (VaelV8Val *)val_ptr;
    if (!box || !out) return VAEL_V8_ERR_INVALID;
    VaelV8Scope sc;
    v8_scope_enter(&sc, box->vis);
    *out = v8__Value__BooleanValue(box->global, box->vis->isolate) ? 1u : 0u;
    v8_scope_leave(&sc);
    return VAEL_V8_OK;
}

int32_t vael_v8_val_as_f64(void *val_ptr, double *out) {
    VaelV8Val *box = (VaelV8Val *)val_ptr;
    if (!box || !out) return VAEL_V8_ERR_INVALID;
    VaelV8Scope sc;
    v8_scope_enter(&sc, box->vis);
    V8MaybeDouble md;
    md.has_value = false;
    md.value = 0.0;
    v8__Value__NumberValue(box->global, sc.ctx, &md);
    v8_scope_leave(&sc);
    if (!md.has_value) return VAEL_V8_ERR_EXCEPTION;
    *out = md.value;
    return VAEL_V8_OK;
}

int32_t vael_v8_val_as_str(void *val_ptr,
                           uint8_t *out_buf, size_t out_cap, size_t *out_len) {
    VaelV8Val *box = (VaelV8Val *)val_ptr;
    if (!box) return VAEL_V8_ERR_INVALID;
    VaelV8Scope sc;
    v8_scope_enter(&sc, box->vis);
    const void *s = v8__Value__ToString(box->global, sc.ctx);
    int32_t rc = s ? v8_string_to_buf(box->vis->isolate, s, out_buf, out_cap, out_len)
                   : VAEL_V8_ERR_EXCEPTION;
    v8_scope_leave(&sc);
    return rc;
}

int32_t vael_v8_val_bytes_ptr(void *val_ptr, uint64_t *out_ptr, size_t *out_len) {
    VaelV8Val *box = (VaelV8Val *)val_ptr;
    if (!box || !out_ptr || !out_len) return VAEL_V8_ERR_INVALID;
    VaelV8Scope sc;
    v8_scope_enter(&sc, box->vis);
    int32_t rc = VAEL_V8_ERR_INVALID;
    if (v8__Value__IsArrayBufferView(box->global)) {
        const void *ab = v8__ArrayBufferView__Buffer(box->global);
        size_t off = v8__ArrayBufferView__ByteOffset(box->global);
        size_t len = v8__ArrayBufferView__ByteLength(box->global);
        const uint8_t *ptr = ab ? (const uint8_t *)v8__ArrayBuffer__Data(ab) : NULL;
        /* Never report OK with ptr == NULL && len > 0; a detached backing
           buffer (WasDetached) is likewise invalid, matching QuickJS. */
        if (ab && !v8__ArrayBuffer__WasDetached(ab) && (ptr || len == 0)) {
            *out_ptr = (uint64_t)(uintptr_t)(ptr ? ptr + off : NULL);
            *out_len = len;
            rc = VAEL_V8_OK;
        }
    } else if (v8__Value__IsArrayBuffer(box->global)) {
        size_t len = v8__ArrayBuffer__ByteLength(box->global);
        const uint8_t *ptr = (const uint8_t *)v8__ArrayBuffer__Data(box->global);
        if (!v8__ArrayBuffer__WasDetached(box->global) && (ptr || len == 0)) {
            *out_ptr = (uint64_t)(uintptr_t)ptr;
            *out_len = len;
            rc = VAEL_V8_OK;
        }
    }
    v8_scope_leave(&sc);
    return rc;
}

int32_t vael_v8_val_as_bytes(void *val_ptr,
                             uint8_t *out_buf, size_t out_cap, size_t *out_len) {
    VaelV8Val *box = (VaelV8Val *)val_ptr;
    if (!box) return VAEL_V8_ERR_INVALID;
    VaelV8Scope sc;
    v8_scope_enter(&sc, box->vis);
    int32_t rc = VAEL_V8_ERR_INVALID;
    if (v8__Value__IsArrayBufferView(box->global)) {
        const void *ab = v8__ArrayBufferView__Buffer(box->global);
        size_t off = v8__ArrayBufferView__ByteOffset(box->global);
        size_t len = v8__ArrayBufferView__ByteLength(box->global);
        const uint8_t *ptr = ab ? (const uint8_t *)v8__ArrayBuffer__Data(ab) : NULL;
        if (ab && !v8__ArrayBuffer__WasDetached(ab) && (ptr || len == 0)) {
            rc = write_bytes((const char *)(ptr ? ptr + off : (const uint8_t *)""), len, out_buf, out_cap, out_len);
        }
    } else if (v8__Value__IsArrayBuffer(box->global)) {
        size_t len = v8__ArrayBuffer__ByteLength(box->global);
        const uint8_t *ptr = (const uint8_t *)v8__ArrayBuffer__Data(box->global);
        if (!v8__ArrayBuffer__WasDetached(box->global) && (ptr || len == 0)) {
            rc = write_bytes((const char *)(ptr ? ptr : (const uint8_t *)""), len, out_buf, out_cap, out_len);
        }
    }
    v8_scope_leave(&sc);
    return rc;
}

void *vael_v8_val_get_prop(void *obj_ptr, const uint8_t *key, size_t key_len,
                           uint8_t *err_buf, size_t err_cap, size_t *err_len) {
    VaelV8Val *obj = (VaelV8Val *)obj_ptr;
    if (!obj || !key || key_len == 0) return NULL;
    VaelV8Scope sc;
    v8_scope_enter(&sc, obj->vis);
    uintptr_t tc[8];
    v8__TryCatch__CONSTRUCT(tc, obj->vis->isolate);
    const void *k = v8_str(obj->vis->isolate, (const char *)key, key_len);
    const void *v = v8__Object__Get(obj->global, sc.ctx, k);
    void *res = NULL;
    if (!v || v8__TryCatch__HasCaught(tc)) {
        format_try_catch(obj->vis->isolate, sc.ctx, tc, err_buf, err_cap, err_len);
    } else {
        res = box_v8_val(obj->vis, v);
    }
    v8__TryCatch__DESTRUCT(tc);
    v8_scope_leave(&sc);
    return res;
}

int32_t vael_v8_val_set_prop(void *obj_ptr, const uint8_t *key, size_t key_len,
                             void *val_ptr,
                             uint8_t *err_buf, size_t err_cap, size_t *err_len) {
    VaelV8Val *obj = (VaelV8Val *)obj_ptr;
    VaelV8Val *val = (VaelV8Val *)val_ptr;
    if (!obj || !val || !key || key_len == 0) return VAEL_V8_ERR_INVALID;
    VaelV8Scope sc;
    v8_scope_enter(&sc, obj->vis);
    uintptr_t tc[8];
    v8__TryCatch__CONSTRUCT(tc, obj->vis->isolate);
    const void *k = v8_str(obj->vis->isolate, (const char *)key, key_len);
    int r = v8__Object__Set(obj->global, sc.ctx, k, val->global);
    int32_t rc = VAEL_V8_OK;
    if (r != V8_MAYBE_TRUE || v8__TryCatch__HasCaught(tc)) {
        format_try_catch(obj->vis->isolate, sc.ctx, tc, err_buf, err_cap, err_len);
        rc = VAEL_V8_ERR_EXCEPTION;
    }
    v8__TryCatch__DESTRUCT(tc);
    v8_scope_leave(&sc);
    return rc;
}

int32_t vael_v8_val_array_len(void *arr_ptr, uint64_t *out_len) {
    VaelV8Val *arr = (VaelV8Val *)arr_ptr;
    if (!arr || !out_len) return VAEL_V8_ERR_INVALID;
    VaelV8Scope sc;
    v8_scope_enter(&sc, arr->vis);
    int32_t rc = VAEL_V8_ERR_INVALID;
    if (v8__Value__IsArray(arr->global)) {
        *out_len = (uint64_t)v8__Array__Length(arr->global);
        rc = VAEL_V8_OK;
    }
    v8_scope_leave(&sc);
    return rc;
}

void *vael_v8_val_get_index(void *arr_ptr, uint32_t idx,
                            uint8_t *err_buf, size_t err_cap, size_t *err_len) {
    VaelV8Val *arr = (VaelV8Val *)arr_ptr;
    if (!arr) return NULL;
    VaelV8Scope sc;
    v8_scope_enter(&sc, arr->vis);
    uintptr_t tc[8];
    v8__TryCatch__CONSTRUCT(tc, arr->vis->isolate);
    const void *v = v8__Object__GetIndex(arr->global, sc.ctx, idx);
    void *res = NULL;
    if (!v || v8__TryCatch__HasCaught(tc)) {
        format_try_catch(arr->vis->isolate, sc.ctx, tc, err_buf, err_cap, err_len);
    } else {
        res = box_v8_val(arr->vis, v);
    }
    v8__TryCatch__DESTRUCT(tc);
    v8_scope_leave(&sc);
    return res;
}

int32_t vael_v8_val_set_index(void *arr_ptr, uint32_t idx, void *val_ptr,
                              uint8_t *err_buf, size_t err_cap, size_t *err_len) {
    VaelV8Val *arr = (VaelV8Val *)arr_ptr;
    VaelV8Val *val = (VaelV8Val *)val_ptr;
    if (!arr || !val) return VAEL_V8_ERR_INVALID;
    VaelV8Scope sc;
    v8_scope_enter(&sc, arr->vis);
    uintptr_t tc[8];
    v8__TryCatch__CONSTRUCT(tc, arr->vis->isolate);
    int r = v8__Object__SetIndex(arr->global, sc.ctx, idx, val->global);
    int32_t rc = VAEL_V8_OK;
    if (r != V8_MAYBE_TRUE || v8__TryCatch__HasCaught(tc)) {
        format_try_catch(arr->vis->isolate, sc.ctx, tc, err_buf, err_cap, err_len);
        rc = VAEL_V8_ERR_EXCEPTION;
    }
    v8__TryCatch__DESTRUCT(tc);
    v8_scope_leave(&sc);
    return rc;
}

void *vael_v8_val_call(void *fn_ptr, void *this_ptr,
                       void *const *arg_ptrs, size_t argc,
                       uint8_t *err_buf, size_t err_cap, size_t *err_len) {
    VaelV8Val *fn = (VaelV8Val *)fn_ptr;
    if (!fn) return NULL;
    VaelV8Scope sc;
    v8_scope_enter(&sc, fn->vis);
    uintptr_t tc[8];
    v8__TryCatch__CONSTRUCT(tc, fn->vis->isolate);

    const void *recv = this_ptr ? ((VaelV8Val *)this_ptr)->global : v8__Undefined(fn->vis->isolate);
    const void **argv = NULL;
    if (argc > 0) {
        argv = (const void **)malloc(argc * sizeof(void *));
        if (!argv) {
            write_err_cstr("out of memory", err_buf, err_cap, err_len);
            v8__TryCatch__DESTRUCT(tc);
            v8_scope_leave(&sc);
            return NULL;
        }
        for (size_t i = 0; i < argc; i++) {
            argv[i] = arg_ptrs[i] ? ((VaelV8Val *)arg_ptrs[i])->global : v8__Undefined(fn->vis->isolate);
        }
    }
    const void *v = v8__Function__Call(fn->global, sc.ctx, recv, (int)argc, argv);
    free(argv);
    void *res = NULL;
    if (!v || v8__TryCatch__HasCaught(tc)) {
        format_try_catch(fn->vis->isolate, sc.ctx, tc, err_buf, err_cap, err_len);
    } else {
        vael_v8_pump_tasks(fn->vis->isolate);
        res = box_v8_val(fn->vis, v);
    }
    v8__TryCatch__DESTRUCT(tc);
    v8_scope_leave(&sc);
    return res;
}

uint64_t vael_v8_call_argc(void *info_ptr) {
    VaelV8CallInfo *info = (VaelV8CallInfo *)info_ptr;
    if (!info || !info->fn_info) return 0;
    int n = v8__FunctionCallbackInfo__Length(info->fn_info);
    return n > 0 ? (uint64_t)n : 0;
}

void *vael_v8_call_arg(void *info_ptr, uint32_t idx) {
    VaelV8CallInfo *info = (VaelV8CallInfo *)info_ptr;
    if (!info || !info->fn_info) return NULL;
    if ((int)idx >= v8__FunctionCallbackInfo__Length(info->fn_info)) return NULL;
    const void *v = v8__FunctionCallbackInfo__Get(info->fn_info, (int)idx);
    return box_v8_val(info->vis, v);
}

void *vael_v8_call_iso(void *info_ptr) {
    VaelV8CallInfo *info = (VaelV8CallInfo *)info_ptr;
    return info ? (void *)info->vis : NULL;
}

void *vael_v8_call_new_uint8_array_ptr(void *info_ptr, uint64_t data_ptr, size_t len) {
    VaelV8CallInfo *info = (VaelV8CallInfo *)info_ptr;
    if (!info || !info->vis) return NULL;
    if (len > 0 && data_ptr == 0) return NULL;
    return vael_v8_val_uint8_array((void *)info->vis, (const uint8_t *)(uintptr_t)data_ptr, len);
}

void vael_v8_call_set_return(void *info_ptr, void *val_ptr) {
    VaelV8CallInfo *info = (VaelV8CallInfo *)info_ptr;
    VaelV8Val *v = (VaelV8Val *)val_ptr;
    if (!info || !v || !v->global) return;
    if (info->ret_global) {
        v8__Global__Reset(info->ret_global);
    }
    info->ret_global = v8__Global__New(info->vis->isolate, v->global);
}

void vael_v8_call_set_error(void *info_ptr, const uint8_t *msg, size_t msg_len) {
    VaelV8CallInfo *info = (VaelV8CallInfo *)info_ptr;
    if (!info) return;
    size_t copy = msg_len < sizeof(info->err_msg) - 1 ? msg_len : sizeof(info->err_msg) - 1;
    if (copy > 0 && msg) memcpy(info->err_msg, msg, copy);
    info->err_msg[copy] = '\0';
    info->has_err = 1;
}

static void vael_v8_host_trampoline(const void *fn_info) {
    const void *ext = v8__FunctionCallbackInfo__Data(fn_info);
    if (!ext) return;
    VaelV8CbData *cbd = (VaelV8CbData *)v8__External__Value(ext);
    if (!cbd || !cbd->cb || !cbd->vis) return;

    VaelV8CallInfo info;
    memset(&info, 0, sizeof(info));
    info.vis = cbd->vis;
    info.ctx = v8__Isolate__GetCurrentContext(cbd->vis->isolate);
    info.fn_info = fn_info;

    int32_t rc = cbd->cb(cbd->callback_id, &info);
    if (rc != VAEL_V8_OK || info.has_err) {
        if (info.ret_global) v8__Global__Reset(info.ret_global);
        const char *msg = info.err_msg[0] ? info.err_msg : "host callback failed";
        const void *err = v8__Exception__Error(v8_str(cbd->vis->isolate, msg, strlen(msg)));
        v8__Isolate__ThrowException(cbd->vis->isolate, err);
        return;
    }
    if (info.ret_global) {
        uintptr_t *rv = v8__FunctionCallbackInfo__GetReturnValue(fn_info);
        v8__ReturnValue__Value__Set(&rv, info.ret_global);
        v8__Global__Reset(info.ret_global);
    }
    /* Host callbacks are the embedder's per-operation boundary with JS:
     * deliver any queued platform tasks (e.g. FinalizationRegistry
     * cleanup) here so they are not starved while JS keeps running. */
    vael_v8_pump_platform_tasks(cbd->vis->isolate);
}

int32_t vael_v8_register_host_fn(void *iso_ptr,
                                 const uint8_t *name, size_t name_len,
                                 uint64_t callback_id,
                                 VaelV8HostCallback cb,
                                 uint8_t *err_buf, size_t err_cap, size_t *err_len) {
    VaelV8Isolate *vis = (VaelV8Isolate *)iso_ptr;
    if (!vis || !name || name_len == 0 || !cb) return VAEL_V8_ERR_INVALID;

    VaelV8CbData *cbd = (VaelV8CbData *)malloc(sizeof(VaelV8CbData));
    if (!cbd) return VAEL_V8_ERR_NOMEM;
    cbd->callback_id = callback_id;
    cbd->cb = cb;
    cbd->vis = vis;
    cbd->next = vis->cb_data_head;
    vis->cb_data_head = cbd;

    VaelV8Scope sc;
    v8_scope_enter(&sc, vis);
    uintptr_t tc[8];
    v8__TryCatch__CONSTRUCT(tc, vis->isolate);

    const void *ext = v8__External__New(vis->isolate, cbd);
    const void *fn = v8__Function__New(sc.ctx, vael_v8_host_trampoline, ext, 0, 0, 0);
    int32_t rc = VAEL_V8_OK;
    if (!fn || v8__TryCatch__HasCaught(tc)) {
        format_try_catch(vis->isolate, sc.ctx, tc, err_buf, err_cap, err_len);
        rc = VAEL_V8_ERR_EXCEPTION;
        /* Function creation failed: no JS function holds `cbd` yet, so
         * it is safe to unlink and free it here (before Object__Set). */
        struct VaelV8CbData **pp = &vis->cb_data_head;
        while (*pp) {
            if (*pp == cbd) {
                *pp = cbd->next;
                break;
            }
            pp = &(*pp)->next;
        }
        free(cbd);
    } else {
        const void *global = v8__Context__Global(sc.ctx);
        const void *key = v8_str(vis->isolate, (const char *)name, name_len);
        int r = v8__Object__Set(global, sc.ctx, key, fn);
        if (r != V8_MAYBE_TRUE || v8__TryCatch__HasCaught(tc)) {
            format_try_catch(vis->isolate, sc.ctx, tc, err_buf, err_cap, err_len);
            rc = VAEL_V8_ERR_EXCEPTION;
        }
        /* Once `fn` has been passed to Object__Set the JS function may
         * retain `cbd` (via its External) even on a failed Set, so keep
         * it linked until isolate teardown frees it. */
    }

    v8__TryCatch__DESTRUCT(tc);
    v8_scope_leave(&sc);
    return rc;
}

/* --- import.meta.url, dynamic import(), PromiseResolver, and global() --- */

typedef void (*V8HostInitImportMetaCb)(const void *context, const void *module, const void *meta);
typedef const void *(*V8HostImportDynamicallyCb)(
    const void *context,
    const void *host_defined_options,
    const void *resource_name,
    const void *specifier,
    const void *import_attributes);

extern void v8__Isolate__SetHostInitializeImportMetaObjectCallback(void *isolate, V8HostInitImportMetaCb cb);
extern void v8__Isolate__SetHostImportModuleDynamicallyCallback(void *isolate, V8HostImportDynamicallyCb cb);
extern int v8__Module__ScriptId(const void *self);
extern const void *v8__Promise__Then(const void *self, const void *context, const void *handler);
extern const void *v8__Promise__Resolver__New(const void *context);
extern const void *v8__Promise__Resolver__GetPromise(const void *self);
extern int v8__Promise__Resolver__Resolve(const void *self, const void *context, const void *value);
extern int v8__Promise__Resolver__Reject(const void *self, const void *context, const void *value);
extern void v8__Isolate__TerminateExecution(void *isolate);
extern void v8__Isolate__CancelTerminateExecution(void *isolate);

static void vael_v8_init_import_meta(const void *context, const void *module, const void *meta) {
    void *isolate = v8__Isolate__GetCurrent();
    if (!isolate || !meta) return;
    VaelV8Isolate *vis = (VaelV8Isolate *)v8__Isolate__GetData(isolate, 0);
    const char *url = "<module>";
    if (vis && module) {
        int mid = v8__Module__ScriptId(module);
        const char *table_url = vael_v8_lookup_script_id_url(vis, mid);
        if (table_url) {
            const void *k = v8_str(isolate, "url", 3);
            const void *v = v8_str(isolate, table_url, strlen(table_url));
            v8__Object__Set(meta, context, k, v);
            return;
        }
        if (vis->root_mod_name && vis->root_mod_script_id == mid) {
            const void *k = v8_str(isolate, "url", 3);
            const void *v = v8_str(isolate, vis->root_mod_name, vis->root_mod_name_len);
            v8__Object__Set(meta, context, k, v);
            return;
        }
        for (size_t i = 0; i < vis->module_count; i++) {
            if (vis->modules[i].compiled_global && v8__Module__ScriptId(vis->modules[i].compiled_global) == mid) {
                url = vis->modules[i].name;
                break;
            }
        }
    }
    const void *k = v8_str(isolate, "url", 3);
    const void *v = v8_str(isolate, url, strlen(url));
    v8__Object__Set(meta, context, k, v);
}

/* onFulfilled handler for a dynamically imported module whose evaluation
 * promise is still pending (top-level await): ignore the evaluation
 * result and fulfill the chained promise with the module namespace,
 * carried as this function's data. Chaining via v8__Promise__Then with
 * only this handler propagates a later evaluation rejection to the
 * chained promise unchanged, so no resolver/Global bookkeeping is
 * needed here. */
static void vael_v8_dynamic_import_return_ns(const void *info) {
    const void *ns = v8__FunctionCallbackInfo__Data(info);
    if (!ns) {
        void *isolate = v8__FunctionCallbackInfo__GetIsolate(info);
        ns = isolate ? v8__Undefined(isolate) : NULL;
    }
    uintptr_t *rv = v8__FunctionCallbackInfo__GetReturnValue(info);
    v8__ReturnValue__Value__Set(&rv, ns);
}

static const void *vael_v8_import_dynamically(
    const void *context,
    const void *host_defined_options,
    const void *resource_name,
    const void *specifier,
    const void *import_attributes) {
    (void)host_defined_options;
    (void)resource_name;
    (void)import_attributes;
    void *isolate = v8__Isolate__GetCurrent();
    if (!isolate) return NULL;
    const void *resolver = v8__Promise__Resolver__New(context);
    if (!resolver) return NULL;
    const void *promise = v8__Promise__Resolver__GetPromise(resolver);

    const void *mod = vael_v8_resolve_module(context, specifier, NULL, NULL);
    if (!mod) {
        v8__Promise__Resolver__Reject(resolver, context, v8_str(isolate, "dynamic import failed", 21));
        return promise;
    }
    /* v8::Module::Status: 0=uninstantiated, 1=instantiating,
     * 2=instantiated, 3=evaluating, 4=evaluated, 5=errored. An already
     * evaluated builtin (e.g. node:path, linked and evaluated during
     * bootstrap) must resolve to its existing namespace instead of
     * failing a redundant instantiate/evaluate. */
    int status = v8__Module__GetStatus(mod);
    if (status == 5) {
        static const char mod_errored[] = "dynamic import module errored";
        v8__Promise__Resolver__Reject(resolver, context, v8_str(isolate, mod_errored, sizeof(mod_errored) - 1));
        return promise;
    }
    /* Only an already-evaluated module (status 4) may shortcut straight to
     * its namespace. A module still evaluating (status 3) may be pending on
     * top-level await or may later reject, so it falls through to the
     * instantiate/evaluate path below instead. */
    if (status == 4) {
        vael_v8_pump_tasks(isolate);
        const void *ns = v8__Module__GetModuleNamespace(mod);
        v8__Promise__Resolver__Resolve(resolver, context, ns ? ns : v8__Undefined(isolate));
        return promise;
    }
    if (status != 2 && status != 3) {
        int inst = v8__Module__InstantiateModule(mod, context, vael_v8_resolve_module, NULL);
        if (inst != V8_MAYBE_TRUE) {
            int status2 = v8__Module__GetStatus(mod);
            if (status2 == 4) {
                const void *ns = v8__Module__GetModuleNamespace(mod);
                v8__Promise__Resolver__Resolve(resolver, context, ns ? ns : v8__Undefined(isolate));
                return promise;
            }
            if (status2 == 5) {
                static const char mod_errored[] = "dynamic import module errored";
                v8__Promise__Resolver__Reject(resolver, context, v8_str(isolate, mod_errored, sizeof(mod_errored) - 1));
                return promise;
            }
            if (status2 != 2 && status2 != 3) {
                v8__Promise__Resolver__Reject(resolver, context, v8_str(isolate, "dynamic import instantiate failed", 33));
                return promise;
            }
        }
    }
    const void *eval_val = v8__Module__Evaluate(mod, context);
    vael_v8_pump_tasks(isolate);
    if (!eval_val) {
        /* A module evaluated concurrently may report no result here but
         * still have a usable namespace. */
        if (v8__Module__GetStatus(mod) == 4) {
            const void *ns = v8__Module__GetModuleNamespace(mod);
            v8__Promise__Resolver__Resolve(resolver, context, ns ? ns : v8__Undefined(isolate));
            return promise;
        }
        v8__Promise__Resolver__Reject(resolver, context, v8_str(isolate, "dynamic import evaluate failed", 30));
        return promise;
    }
    if (v8__Value__IsPromise(eval_val) && v8__Promise__State(eval_val) == V8_PROMISE_REJECTED) {
        v8__Promise__Resolver__Reject(resolver, context, v8__Promise__Result(eval_val));
        return promise;
    }
    if (v8__Value__IsPromise(eval_val) && v8__Promise__State(eval_val) == V8_PROMISE_PENDING) {
        /* Evaluation is suspended on top-level await and may still
         * reject: do not resolve with the namespace yet. Return a
         * promise chained onto the evaluation promise whose fulfillment
         * yields the namespace (carried as the handler's function data);
         * a later rejection propagates through the chain unchanged. */
        const void *pending_ns = v8__Module__GetModuleNamespace(mod);
        const void *return_ns_fn = v8__Function__New(
            context, vael_v8_dynamic_import_return_ns,
            pending_ns ? pending_ns : v8__Undefined(isolate), 1, 0, 0);
        const void *chained = return_ns_fn
            ? v8__Promise__Then(eval_val, context, return_ns_fn)
            : NULL;
        if (chained) return chained;
        v8__Promise__Resolver__Reject(resolver, context, v8_str(isolate, "dynamic import evaluate failed", 30));
        return promise;
    }
    const void *ns = v8__Module__GetModuleNamespace(mod);
    v8__Promise__Resolver__Resolve(resolver, context, ns ? ns : v8__Undefined(isolate));
    return promise;
}

void vael_v8_enable_dynamic_import(void *iso_ptr) {
    VaelV8Isolate *vis = (VaelV8Isolate *)iso_ptr;
    if (!vis || !vis->isolate) return;
    v8__Isolate__SetHostInitializeImportMetaObjectCallback(vis->isolate, vael_v8_init_import_meta);
    v8__Isolate__SetHostImportModuleDynamicallyCallback(vis->isolate, vael_v8_import_dynamically);
}

void *vael_v8_global_object(void *iso_ptr) {
    VaelV8Isolate *vis = (VaelV8Isolate *)iso_ptr;
    if (!vis) return NULL;
    VaelV8Scope sc;
    v8_scope_enter(&sc, vis);
    void *res = box_v8_val(vis, v8__Context__Global(sc.ctx));
    v8_scope_leave(&sc);
    return res;
}

typedef struct VaelV8PromiseResolver {
    VaelV8Isolate *vis;
    const void *resolver_global;
} VaelV8PromiseResolver;

void *vael_v8_promise_resolver_new(void *iso_ptr) {
    VaelV8Isolate *vis = (VaelV8Isolate *)iso_ptr;
    if (!vis) return NULL;
    VaelV8Scope sc;
    v8_scope_enter(&sc, vis);
    const void *r = v8__Promise__Resolver__New(sc.ctx);
    VaelV8PromiseResolver *pr = NULL;
    if (r) {
        pr = (VaelV8PromiseResolver *)malloc(sizeof(VaelV8PromiseResolver));
        if (pr) {
            pr->vis = vis;
            pr->resolver_global = v8__Global__New(vis->isolate, r);
        }
    }
    v8_scope_leave(&sc);
    return pr;
}

void *vael_v8_promise_resolver_promise(void *pr_ptr) {
    VaelV8PromiseResolver *pr = (VaelV8PromiseResolver *)pr_ptr;
    if (!pr || !pr->resolver_global) return NULL;
    VaelV8Scope sc;
    v8_scope_enter(&sc, pr->vis);
    const void *p = v8__Promise__Resolver__GetPromise(pr->resolver_global);
    void *res = box_v8_val(pr->vis, p);
    v8_scope_leave(&sc);
    return res;
}

int32_t vael_v8_promise_resolver_resolve(void *pr_ptr, void *val_ptr) {
    VaelV8PromiseResolver *pr = (VaelV8PromiseResolver *)pr_ptr;
    VaelV8Val *v = (VaelV8Val *)val_ptr;
    if (!pr || !v || !pr->resolver_global || !v->global) return VAEL_V8_ERR_INVALID;
    VaelV8Scope sc;
    v8_scope_enter(&sc, pr->vis);
    int r = v8__Promise__Resolver__Resolve(pr->resolver_global, sc.ctx, v->global);
    vael_v8_pump_tasks(pr->vis->isolate);
    v8_scope_leave(&sc);
    return r == V8_MAYBE_TRUE ? VAEL_V8_OK : VAEL_V8_ERR_EXCEPTION;
}

int32_t vael_v8_promise_resolver_reject(void *pr_ptr, void *val_ptr) {
    VaelV8PromiseResolver *pr = (VaelV8PromiseResolver *)pr_ptr;
    VaelV8Val *v = (VaelV8Val *)val_ptr;
    if (!pr || !v || !pr->resolver_global || !v->global) return VAEL_V8_ERR_INVALID;
    VaelV8Scope sc;
    v8_scope_enter(&sc, pr->vis);
    int r = v8__Promise__Resolver__Reject(pr->resolver_global, sc.ctx, v->global);
    vael_v8_pump_tasks(pr->vis->isolate);
    v8_scope_leave(&sc);
    return r == V8_MAYBE_TRUE ? VAEL_V8_OK : VAEL_V8_ERR_EXCEPTION;
}

void vael_v8_promise_resolver_free(void *pr_ptr) {
    VaelV8PromiseResolver *pr = (VaelV8PromiseResolver *)pr_ptr;
    if (!pr) return;
    if (pr->resolver_global) {
        v8__Global__Reset(pr->resolver_global);
    }
    free(pr);
}

void vael_v8_isolate_terminate_execution(void *iso_ptr) {
    VaelV8Isolate *vis = (VaelV8Isolate *)iso_ptr;
    if (vis && vis->isolate) v8__Isolate__TerminateExecution(vis->isolate);
}

void vael_v8_isolate_cancel_terminate_execution(void *iso_ptr) {
    VaelV8Isolate *vis = (VaelV8Isolate *)iso_ptr;
    if (vis && vis->isolate) v8__Isolate__CancelTerminateExecution(vis->isolate);
}
