/*
 * VaelJS Real WASM Playground (`vael-quickjs-wasm`)
 *
 * Clean C11 reactor shim wrapping NeoTales' patched QuickJS-NG 0.18.0 for
 * wasm32-wasi. Provides:
 *   - playground_alloc / playground_free
 *   - playground_result_ptr / playground_result_len
 *   - playground_info
 *   - playground_eval
 *   - run_playground
 */

#include <stdint.h>
#include <stddef.h>
#include <stdlib.h>
#include <string.h>
#include <stdio.h>

#include "quickjs.h"

#define PLAYGROUND_MAX_REQUEST_BYTES   (4u * 1024u * 1024u)
#define PLAYGROUND_MAX_FILES           128u
#define PLAYGROUND_MIN_MEMORY_LIMIT    (1u * 1024u * 1024u)
#define PLAYGROUND_DEFAULT_MEM_LIMIT   (16u * 1024u * 1024u)
#define PLAYGROUND_MAX_MEMORY_LIMIT    (32u * 1024u * 1024u)
#define PLAYGROUND_STACK_SIZE_BYTES    (256u * 1024u)
#define PLAYGROUND_MIN_INTERRUPT       10u
#define PLAYGROUND_DEFAULT_INTERRUPT   5000u
#define PLAYGROUND_MAX_INTERRUPT       50000u
#define PLAYGROUND_MAX_STREAM_BYTES    (512u * 1024u)
#define PLAYGROUND_MAX_LOG_ENTRIES     4096u

static const char *PLAYGROUND_TRUNCATION_NOTICE = "[output truncated at 512 KiB]\n";

/* Managed last-result buffer for JS host reads */
static uint8_t *g_result_buf = NULL;
static size_t g_result_len = 0;

static size_t set_result_bytes(const char *data, size_t len) {
    free(g_result_buf);
    g_result_buf = NULL;
    g_result_len = 0;

    uint8_t *buf = (uint8_t *)malloc(len + 1);
    if (!buf) {
        return 0;
    }
    if (len > 0 && data) {
        memcpy(buf, data, len);
    }
    buf[len] = '\0';
    g_result_buf = buf;
    g_result_len = len;
    return len;
}

static size_t set_result_cstr(const char *s) {
    if (!s) s = "";
    return set_result_bytes(s, strlen(s));
}

__attribute__((export_name("playground_alloc")))
uint8_t *playground_alloc(size_t len) {
    return (uint8_t *)malloc(len > 0 ? len : 1);
}

__attribute__((export_name("playground_free")))
void playground_free(uint8_t *ptr) {
    free(ptr);
}

__attribute__((export_name("playground_result_ptr")))
const uint8_t *playground_result_ptr(void) {
    return g_result_buf;
}

__attribute__((export_name("playground_result_len")))
size_t playground_result_len(void) {
    return g_result_len;
}

__attribute__((export_name("playground_info")))
size_t playground_info(void) {
    static const char INFO_JSON[] =
        "{\"engine\":\"vael-quickjs-wasm\","
        "\"target\":\"wasm32-wasi\","
        "\"quickjsVersion\":\"0.18.0\","
        "\"features\":[\"es2024\",\"tla\",\"regexp-v\",\"virtual-modules\","
        "\"console-capture\",\"interrupt-budget\",\"memory-limit\"]}";
    return set_result_bytes(INFO_JSON, sizeof(INFO_JSON) - 1);
}

/* ---------------- Growable byte buffer ---------------- */

typedef struct ByteBuf {
    char *data;
    size_t len;
    size_t cap;
    int truncated;
} ByteBuf;

static void bytebuf_free(ByteBuf *b) {
    free(b->data);
    b->data = NULL;
    b->len = 0;
    b->cap = 0;
    b->truncated = 0;
}

static int bytebuf_reserve(ByteBuf *b, size_t need) {
    if (need <= b->cap) return 1;
    size_t new_cap = b->cap ? b->cap * 2 : 256;
    while (new_cap < need) {
        if (new_cap > (SIZE_MAX / 2)) {
            new_cap = need;
            break;
        }
        new_cap *= 2;
    }
    char *p = (char *)realloc(b->data, new_cap);
    if (!p) return 0;
    b->data = p;
    b->cap = new_cap;
    return 1;
}

static void bytebuf_append_raw(ByteBuf *b, const char *s, size_t n) {
    if (!s || n == 0) return;
    if (!bytebuf_reserve(b, b->len + n + 1)) return;
    memcpy(b->data + b->len, s, n);
    b->len += n;
    b->data[b->len] = '\0';
}

static void bytebuf_append_capped(ByteBuf *b, const char *s, size_t n, size_t cap_limit) {
    if (b->truncated) return;
    if (b->len + n <= cap_limit) {
        bytebuf_append_raw(b, s, n);
        return;
    }
    size_t avail = cap_limit > b->len ? cap_limit - b->len : 0;
    if (avail > 0) {
        bytebuf_append_raw(b, s, avail);
    }
    bytebuf_append_raw(b, PLAYGROUND_TRUNCATION_NOTICE, strlen(PLAYGROUND_TRUNCATION_NOTICE));
    b->truncated = 1;
}

/* ---------------- Virtual files & log entries ---------------- */

typedef struct VirtualFile {
    char *path;
    char *content;
    size_t content_len;
} VirtualFile;

typedef struct LogEntry {
    const char *level;
    char *text;
    size_t text_len;
} LogEntry;

typedef struct PlaygroundState {
    uint64_t interrupt_count;
    uint64_t interrupt_budget;
    int interrupted;

    VirtualFile *files;
    size_t file_count;

    LogEntry *logs;
    size_t log_count;
    size_t log_cap;

    ByteBuf stdout_buf;
    ByteBuf stderr_buf;
} PlaygroundState;

static void state_free_logs_and_streams(PlaygroundState *st) {
    for (size_t i = 0; i < st->log_count; i++) {
        free(st->logs[i].text);
    }
    free(st->logs);
    st->logs = NULL;
    st->log_count = 0;
    st->log_cap = 0;
    bytebuf_free(&st->stdout_buf);
    bytebuf_free(&st->stderr_buf);
}

static void free_virtual_files(VirtualFile *files, size_t count) {
    for (size_t i = 0; i < count; i++) {
        free(files[i].path);
        free(files[i].content);
    }
    free(files);
}

static char *dup_bytes(const char *s, size_t len) {
    char *out = (char *)malloc(len + 1);
    if (!out) return NULL;
    if (len > 0 && s) {
        memcpy(out, s, len);
    }
    out[len] = '\0';
    return out;
}

static void state_push_log(PlaygroundState *st, const char *level, const char *text, size_t len, int is_err) {
    if (st->log_count < PLAYGROUND_MAX_LOG_ENTRIES) {
        if (st->log_count == st->log_cap) {
            size_t new_cap = st->log_cap ? st->log_cap * 2 : 16;
            if (new_cap > PLAYGROUND_MAX_LOG_ENTRIES) new_cap = PLAYGROUND_MAX_LOG_ENTRIES;
            LogEntry *next = (LogEntry *)realloc(st->logs, new_cap * sizeof(LogEntry));
            if (next) {
                st->logs = next;
                st->log_cap = new_cap;
            }
        }
        if (st->log_count < st->log_cap) {
            char *copy = dup_bytes(text, len);
            if (copy) {
                st->logs[st->log_count].level = level;
                st->logs[st->log_count].text = copy;
                st->logs[st->log_count].text_len = len;
                st->log_count++;
            }
        }
    }

    ByteBuf *stream = is_err ? &st->stderr_buf : &st->stdout_buf;
    if (!stream->truncated) {
        if (len + 1 + stream->len <= PLAYGROUND_MAX_STREAM_BYTES) {
            bytebuf_append_raw(stream, text, len);
            bytebuf_append_raw(stream, "\n", 1);
        } else {
            /* Append text + newline through capped helper */
            char *line = (char *)malloc(len + 2);
            if (line) {
                if (len > 0) memcpy(line, text, len);
                line[len] = '\n';
                line[len + 1] = '\0';
                bytebuf_append_capped(stream, line, len + 1, PLAYGROUND_MAX_STREAM_BYTES);
                free(line);
            } else {
                bytebuf_append_capped(stream, text, len, PLAYGROUND_MAX_STREAM_BYTES);
            }
        }
    }
}

/* ---------------- Interrupt handler ---------------- */

static int playground_interrupt_handler(JSContext *ctx, void *opaque) {
    (void)ctx;
    PlaygroundState *st = (PlaygroundState *)opaque;
    if (!st) return 0;
    st->interrupt_count++;
    if (st->interrupt_count > st->interrupt_budget) {
        st->interrupted = 1;
        return 1;
    }
    return 0;
}

/* ---------------- Value & Error formatting ---------------- */

static char *format_js_value_str(JSContext *ctx, JSValueConst val, size_t *out_len) {
    if (JS_IsString(val)) {
        size_t len = 0;
        const char *s = JS_ToCStringLen(ctx, &len, val);
        if (!s) {
            if (out_len) *out_len = 0;
            return dup_bytes("", 0);
        }
        char *res = dup_bytes(s, len);
        JS_FreeCString(ctx, s);
        if (out_len) *out_len = len;
        return res;
    }
    if (JS_IsObject(val) && !JS_IsFunction(ctx, val) && !JS_IsError(val)) {
        JSValue json = JS_JSONStringify(ctx, val, JS_UNDEFINED, JS_UNDEFINED);
        if (!JS_IsException(json) && JS_IsString(json)) {
            size_t len = 0;
            const char *s = JS_ToCStringLen(ctx, &len, json);
            if (s) {
                char *res = dup_bytes(s, len);
                JS_FreeCString(ctx, s);
                JS_FreeValue(ctx, json);
                if (out_len) *out_len = len;
                return res;
            }
        } else if (JS_IsException(json)) {
            JSValue ignored = JS_GetException(ctx);
            JS_FreeValue(ctx, ignored);
        }
        JS_FreeValue(ctx, json);
    }
    size_t len = 0;
    const char *s = JS_ToCStringLen(ctx, &len, val);
    if (!s) {
        if (out_len) *out_len = 0;
        return dup_bytes("", 0);
    }
    char *res = dup_bytes(s, len);
    JS_FreeCString(ctx, s);
    if (out_len) *out_len = len;
    return res;
}

static char *format_js_exception_val(JSContext *ctx, JSValueConst exc) {
    const char *msg = JS_ToCString(ctx, exc);
    if (!msg) {
        return dup_bytes("JavaScript exception", 20);
    }
    char *result = NULL;
    if (JS_IsError(exc)) {
        JSValue stack = JS_GetPropertyStr(ctx, exc, "stack");
        if (!JS_IsUndefined(stack) && !JS_IsNull(stack) && !JS_IsException(stack)) {
            const char *stack_str = JS_ToCString(ctx, stack);
            if (stack_str && stack_str[0] != '\0') {
                size_t mlen = strlen(msg);
                size_t slen = strlen(stack_str);
                result = (char *)malloc(mlen + 1 + slen + 1);
                if (result) {
                    memcpy(result, msg, mlen);
                    result[mlen] = '\n';
                    memcpy(result + mlen + 1, stack_str, slen);
                    result[mlen + 1 + slen] = '\0';
                }
            }
            if (stack_str) JS_FreeCString(ctx, stack_str);
        } else if (JS_IsException(stack)) {
            JSValue ignored = JS_GetException(ctx);
            JS_FreeValue(ctx, ignored);
        }
        JS_FreeValue(ctx, stack);
    }
    if (!result) {
        result = dup_bytes(msg, strlen(msg));
    }
    JS_FreeCString(ctx, msg);
    return result;
}

static char *format_pending_exception(JSContext *ctx) {
    JSValue exc = JS_GetException(ctx);
    char *res = format_js_exception_val(ctx, exc);
    JS_FreeValue(ctx, exc);
    return res;
}

/* ---------------- Console host bindings ---------------- */

static JSValue console_emit(JSContext *ctx, int argc, JSValueConst *argv,
                            const char *level, int is_err) {
    PlaygroundState *st = (PlaygroundState *)JS_GetRuntimeOpaque(JS_GetRuntime(ctx));
    if (!st) return JS_UNDEFINED;

    ByteBuf line = {0};
    for (int i = 0; i < argc; i++) {
        if (i > 0) {
            bytebuf_append_raw(&line, " ", 1);
        }
        size_t part_len = 0;
        char *part = format_js_value_str(ctx, argv[i], &part_len);
        if (part) {
            bytebuf_append_raw(&line, part, part_len);
            free(part);
        }
    }
    state_push_log(st, level, line.data ? line.data : "", line.len, is_err);
    bytebuf_free(&line);
    return JS_UNDEFINED;
}

static JSValue js_console_log(JSContext *ctx, JSValueConst this_val, int argc, JSValueConst *argv) {
    (void)this_val;
    return console_emit(ctx, argc, argv, "log", 0);
}

static JSValue js_console_info(JSContext *ctx, JSValueConst this_val, int argc, JSValueConst *argv) {
    (void)this_val;
    return console_emit(ctx, argc, argv, "info", 0);
}

static JSValue js_console_warn(JSContext *ctx, JSValueConst this_val, int argc, JSValueConst *argv) {
    (void)this_val;
    return console_emit(ctx, argc, argv, "warn", 1);
}

static JSValue js_console_error(JSContext *ctx, JSValueConst this_val, int argc, JSValueConst *argv) {
    (void)this_val;
    return console_emit(ctx, argc, argv, "error", 1);
}

static JSValue js_console_debug(JSContext *ctx, JSValueConst this_val, int argc, JSValueConst *argv) {
    (void)this_val;
    return console_emit(ctx, argc, argv, "debug", 0);
}

static void install_console(JSContext *ctx) {
    JSValue global = JS_GetGlobalObject(ctx);
    JSValue console = JS_NewObject(ctx);
    JS_SetPropertyStr(ctx, console, "log", JS_NewCFunction(ctx, js_console_log, "log", 1));
    JS_SetPropertyStr(ctx, console, "info", JS_NewCFunction(ctx, js_console_info, "info", 1));
    JS_SetPropertyStr(ctx, console, "warn", JS_NewCFunction(ctx, js_console_warn, "warn", 1));
    JS_SetPropertyStr(ctx, console, "error", JS_NewCFunction(ctx, js_console_error, "error", 1));
    JS_SetPropertyStr(ctx, console, "debug", JS_NewCFunction(ctx, js_console_debug, "debug", 1));
    JS_SetPropertyStr(ctx, global, "console", console);
    JS_FreeValue(ctx, global);
}

/* ---------------- Virtual path normalization & module loader ---------------- */

static char *normalize_virtual_path(const char *raw_path) {
    if (!raw_path) return dup_bytes("/", 1);
    size_t len = strlen(raw_path);
    const char **segs = (const char **)malloc((len + 2) * sizeof(const char *));
    size_t *seg_lens = (size_t *)malloc((len + 2) * sizeof(size_t));
    if (!segs || !seg_lens) {
        free(segs);
        free(seg_lens);
        return dup_bytes(raw_path, len);
    }

    size_t depth = 0;
    size_t i = 0;
    while (i < len) {
        while (i < len && raw_path[i] == '/') i++;
        if (i >= len) break;
        size_t start = i;
        while (i < len && raw_path[i] != '/') i++;
        size_t slen = i - start;
        if (slen == 1 && raw_path[start] == '.') {
            continue;
        }
        if (slen == 2 && raw_path[start] == '.' && raw_path[start + 1] == '.') {
            if (depth > 0) depth--;
            continue;
        }
        segs[depth] = raw_path + start;
        seg_lens[depth] = slen;
        depth++;
    }

    size_t total = depth == 0 ? 1 : 0;
    for (size_t k = 0; k < depth; k++) {
        total += 1 + seg_lens[k];
    }
    char *out = (char *)malloc(total + 1);
    if (!out) {
        free(segs);
        free(seg_lens);
        return NULL;
    }
    if (depth == 0) {
        out[0] = '/';
        out[1] = '\0';
    } else {
        size_t pos = 0;
        for (size_t k = 0; k < depth; k++) {
            out[pos++] = '/';
            memcpy(out + pos, segs[k], seg_lens[k]);
            pos += seg_lens[k];
        }
        out[pos] = '\0';
    }
    free(segs);
    free(seg_lens);
    return out;
}

static const VirtualFile *find_virtual_file(const PlaygroundState *st, const char *path) {
    if (!st || !path) return NULL;
    for (size_t i = 0; i < st->file_count; i++) {
        if (strcmp(st->files[i].path, path) == 0) {
            return &st->files[i];
        }
    }
    return NULL;
}

static char *playground_module_normalize(JSContext *ctx,
                                         const char *base_name,
                                         const char *name,
                                         void *opaque) {
    PlaygroundState *st = (PlaygroundState *)opaque;
    if (!name || name[0] == '\0') {
        return js_strdup(ctx, "");
    }
    if (name[0] == '/') {
        char *norm = normalize_virtual_path(name);
        if (!norm) return NULL;
        char *res = js_strdup(ctx, norm);
        free(norm);
        return res;
    }
    if (name[0] == '.') {
        const char *slash = base_name ? strrchr(base_name, '/') : NULL;
        size_t dir_len = slash ? (size_t)(slash - base_name + 1) : 1;
        size_t name_len = strlen(name);
        char *joined = (char *)malloc(dir_len + name_len + 1);
        if (!joined) return NULL;
        if (slash) {
            memcpy(joined, base_name, dir_len);
        } else {
            joined[0] = '/';
        }
        memcpy(joined + dir_len, name, name_len);
        joined[dir_len + name_len] = '\0';

        char *norm = normalize_virtual_path(joined);
        free(joined);
        if (!norm) return NULL;
        char *res = js_strdup(ctx, norm);
        free(norm);
        return res;
    }
    /* Non-relative, non-leading-slash specifier: check exact, then /<name> */
    if (st && find_virtual_file(st, name)) {
        return js_strdup(ctx, name);
    }
    size_t name_len = strlen(name);
    char *with_slash = (char *)malloc(name_len + 2);
    if (with_slash) {
        with_slash[0] = '/';
        memcpy(with_slash + 1, name, name_len + 1);
        char *norm = normalize_virtual_path(with_slash);
        free(with_slash);
        if (norm) {
            if (st && find_virtual_file(st, norm)) {
                char *res = js_strdup(ctx, norm);
                free(norm);
                return res;
            }
            free(norm);
        }
    }
    return js_strdup(ctx, name);
}

static JSModuleDef *playground_module_loader(JSContext *ctx,
                                             const char *module_name,
                                             void *opaque) {
    PlaygroundState *st = (PlaygroundState *)opaque;
    const VirtualFile *vf = find_virtual_file(st, module_name);
    if (!vf) {
        JS_ThrowReferenceError(ctx, "could not load module '%s'", module_name);
        return NULL;
    }
    JSValue func_val = JS_Eval(ctx, vf->content, vf->content_len, module_name,
                               JS_EVAL_TYPE_MODULE | JS_EVAL_FLAG_COMPILE_ONLY);
    if (JS_IsException(func_val)) {
        return NULL;
    }
    JSModuleDef *m = (JSModuleDef *)JS_VALUE_GET_PTR(func_val);
    JSValue meta = JS_GetImportMeta(ctx, m);
    if (!JS_IsException(meta)) {
        JS_DefinePropertyValueStr(ctx, meta, "url", JS_NewString(ctx, module_name), JS_PROP_C_W_E);
        JS_DefinePropertyValueStr(ctx, meta, "main", JS_NewBool(ctx, 0), JS_PROP_C_W_E);
        JS_FreeValue(ctx, meta);
    }
    JS_FreeValue(ctx, func_val);
    return m;
}

/* ---------------- JSON response serializer (isolated helper runtime) ---------------- */

static size_t serialize_response(int ok,
                                 const char *value_str,
                                 const PlaygroundState *st,
                                 const char *error_str,
                                 int include_files) {
    JSRuntime *hrt = JS_NewRuntime();
    if (!hrt) {
        return set_result_cstr("{\"ok\":false,\"value\":null,\"logs\":[],\"stdout\":\"\",\"stderr\":\"\",\"error\":\"failed to allocate serializer runtime\"}");
    }
    JSContext *hctx = JS_NewContext(hrt);
    if (!hctx) {
        JS_FreeRuntime(hrt);
        return set_result_cstr("{\"ok\":false,\"value\":null,\"logs\":[],\"stdout\":\"\",\"stderr\":\"\",\"error\":\"failed to allocate serializer context\"}");
    }

    JSValue obj = JS_NewObject(hctx);
    JS_SetPropertyStr(hctx, obj, "ok", JS_NewBool(hctx, ok ? 1 : 0));
    JS_SetPropertyStr(hctx, obj, "value",
                      value_str ? JS_NewString(hctx, value_str) : JS_NULL);

    JSValue logs_arr = JS_NewArray(hctx);
    if (st) {
        for (size_t i = 0; i < st->log_count; i++) {
            JSValue entry = JS_NewObject(hctx);
            JS_SetPropertyStr(hctx, entry, "level", JS_NewString(hctx, st->logs[i].level));
            JS_SetPropertyStr(hctx, entry, "text",
                              JS_NewStringLen(hctx, st->logs[i].text, st->logs[i].text_len));
            JS_SetPropertyUint32(hctx, logs_arr, (uint32_t)i, entry);
        }
    }
    JS_SetPropertyStr(hctx, obj, "logs", logs_arr);

    JS_SetPropertyStr(hctx, obj, "stdout",
                      st && st->stdout_buf.data
                          ? JS_NewStringLen(hctx, st->stdout_buf.data, st->stdout_buf.len)
                          : JS_NewString(hctx, ""));
    JS_SetPropertyStr(hctx, obj, "stderr",
                      st && st->stderr_buf.data
                          ? JS_NewStringLen(hctx, st->stderr_buf.data, st->stderr_buf.len)
                          : JS_NewString(hctx, ""));
    JS_SetPropertyStr(hctx, obj, "error",
                      error_str ? JS_NewString(hctx, error_str) : JS_NULL);

    if (include_files) {
        JSValue files_obj = JS_NewObject(hctx);
        if (st) {
            for (size_t i = 0; i < st->file_count; i++) {
                JS_SetPropertyStr(hctx, files_obj, st->files[i].path,
                                  JS_NewStringLen(hctx, st->files[i].content, st->files[i].content_len));
            }
        }
        JS_SetPropertyStr(hctx, obj, "files", files_obj);
    }

    JSValue json_val = JS_JSONStringify(hctx, obj, JS_UNDEFINED, JS_UNDEFINED);
    size_t out_len = 0;
    if (!JS_IsException(json_val) && JS_IsString(json_val)) {
        size_t slen = 0;
        const char *s = JS_ToCStringLen(hctx, &slen, json_val);
        if (s) {
            out_len = set_result_bytes(s, slen);
            JS_FreeCString(hctx, s);
        }
    }
    if (out_len == 0) {
        out_len = set_result_cstr("{\"ok\":false,\"value\":null,\"logs\":[],\"stdout\":\"\",\"stderr\":\"\",\"error\":\"failed to serialize response\"}");
    }

    JS_FreeValue(hctx, json_val);
    JS_FreeValue(hctx, obj);
    JS_FreeContext(hctx);
    JS_FreeRuntime(hrt);
    return out_len;
}

/* ---------------- Core sandboxed execution ---------------- */

static size_t execute_sandboxed(const char *entry_name,
                                const char *code,
                                size_t code_len,
                                int is_module,
                                VirtualFile *files,
                                size_t file_count,
                                size_t memory_limit,
                                uint64_t interrupt_budget,
                                int include_files) {
    PlaygroundState st;
    memset(&st, 0, sizeof(st));
    st.interrupt_budget = interrupt_budget;
    st.files = files;
    st.file_count = file_count;

    int ok = 1;
    char *value_str = NULL;
    char *error_str = NULL;

    JSRuntime *rt = JS_NewRuntime();
    if (!rt) {
        size_t n = serialize_response(0, NULL, &st, "failed to create QuickJS runtime", include_files);
        state_free_logs_and_streams(&st);
        return n;
    }

    JS_SetMemoryLimit(rt, memory_limit);
    JS_SetMaxStackSize(rt, PLAYGROUND_STACK_SIZE_BYTES);
    JS_SetRuntimeOpaque(rt, &st);
    JS_SetInterruptHandler(rt, playground_interrupt_handler, &st);
    JS_SetModuleLoaderFunc(rt, playground_module_normalize, playground_module_loader, &st);

    JSContext *ctx = JS_NewContext(rt);
    if (!ctx) {
        JS_FreeRuntime(rt);
        size_t n = serialize_response(0, NULL, &st, "failed to create QuickJS context", include_files);
        state_free_logs_and_streams(&st);
        return n;
    }

    install_console(ctx);

    int eval_flags = is_module ? JS_EVAL_TYPE_MODULE : JS_EVAL_TYPE_GLOBAL;
    JSValue val = JS_Eval(ctx, code, code_len, entry_name, eval_flags);

    if (JS_IsException(val)) {
        ok = 0;
        error_str = format_pending_exception(ctx);
    } else {
        /* Drain pending microtasks / TLA jobs */
        JSContext *job_ctx = NULL;
        int job_rc = 0;
        while ((job_rc = JS_ExecutePendingJob(rt, &job_ctx)) > 0) {
            if (st.interrupted) break;
        }
        if (job_rc < 0) {
            ok = 0;
            error_str = format_pending_exception(job_ctx ? job_ctx : ctx);
        }

        if (ok && is_module) {
            JSPromiseStateEnum pstate = JS_PromiseState(ctx, val);
            if (pstate == JS_PROMISE_REJECTED) {
                ok = 0;
                JSValue reason = JS_PromiseResult(ctx, val);
                error_str = format_js_exception_val(ctx, reason);
                JS_FreeValue(ctx, reason);
            } else if (pstate == JS_PROMISE_PENDING) {
                ok = 0;
                error_str = dup_bytes("top-level await promise remained unsettled", 42);
            }
        } else if (ok && !is_module) {
            if (!JS_IsUndefined(val)) {
                value_str = format_js_value_str(ctx, val, NULL);
            }
        }
    }

    if (st.interrupted && ok) {
        ok = 0;
    }
    if (st.interrupted && (!error_str || error_str[0] == '\0')) {
        free(error_str);
        error_str = dup_bytes("execution interrupted: interrupt budget exceeded", 48);
    }

    JS_FreeValue(ctx, val);
    JS_FreeContext(ctx);
    JS_FreeRuntime(rt);

    size_t res_len = serialize_response(ok, value_str, &st, error_str, include_files);

    free(value_str);
    free(error_str);
    state_free_logs_and_streams(&st);
    return res_len;
}

/* ---------------- Public Entrypoints ---------------- */

__attribute__((export_name("playground_eval")))
size_t playground_eval(const uint8_t *code_ptr, size_t code_len, int is_module) {
    if (code_len > PLAYGROUND_MAX_REQUEST_BYTES) {
        return serialize_response(0, NULL, NULL, "code exceeds maximum size of 4 MiB", 0);
    }
    char *code = dup_bytes((const char *)code_ptr, code_len);
    if (!code) {
        return serialize_response(0, NULL, NULL, "out of memory copying code", 0);
    }
    const char *filename = is_module ? "/module.js" : "/script.js";
    size_t n = execute_sandboxed(filename, code, code_len, is_module ? 1 : 0,
                                 NULL, 0,
                                 PLAYGROUND_DEFAULT_MEM_LIMIT,
                                 PLAYGROUND_DEFAULT_INTERRUPT,
                                 0);
    free(code);
    return n;
}

static size_t clamp_size(double v, size_t lo, size_t hi) {
    if (v != v) return lo; /* NaN */
    if (v <= (double)lo) return lo;
    if (v >= (double)hi) return hi;
    return (size_t)v;
}

__attribute__((export_name("run_playground")))
size_t run_playground(const uint8_t *req_ptr, size_t req_len) {
    if (req_len == 0 || !req_ptr) {
        return serialize_response(0, NULL, NULL, "empty playground request", 1);
    }
    if (req_len > PLAYGROUND_MAX_REQUEST_BYTES) {
        return serialize_response(0, NULL, NULL, "request exceeds maximum size of 4 MiB", 1);
    }

    char *req_buf = dup_bytes((const char *)req_ptr, req_len);
    if (!req_buf) {
        return serialize_response(0, NULL, NULL, "out of memory copying request", 1);
    }

    /* Parse request JSON in an isolated helper runtime */
    JSRuntime *prt = JS_NewRuntime();
    if (!prt) {
        free(req_buf);
        return serialize_response(0, NULL, NULL, "failed to create parser runtime", 1);
    }
    JSContext *pctx = JS_NewContext(prt);
    if (!pctx) {
        JS_FreeRuntime(prt);
        free(req_buf);
        return serialize_response(0, NULL, NULL, "failed to create parser context", 1);
    }

    JSValue root = JS_ParseJSON(pctx, req_buf, req_len, "<request>");
    free(req_buf);

    if (JS_IsException(root)) {
        char *err = format_pending_exception(pctx);
        JS_FreeContext(pctx);
        JS_FreeRuntime(prt);
        size_t n = serialize_response(0, NULL, NULL, err ? err : "invalid request JSON", 1);
        free(err);
        return n;
    }

    if (!JS_IsObject(root) || JS_IsArray(root) || JS_IsNull(root)) {
        JS_FreeValue(pctx, root);
        JS_FreeContext(pctx);
        JS_FreeRuntime(prt);
        return serialize_response(0, NULL, NULL, "request must be a JSON object", 1);
    }

    /* Extract entry */
    JSValue entry_val = JS_GetPropertyStr(pctx, root, "entry");
    if (!JS_IsString(entry_val)) {
        JS_FreeValue(pctx, entry_val);
        JS_FreeValue(pctx, root);
        JS_FreeContext(pctx);
        JS_FreeRuntime(prt);
        return serialize_response(0, NULL, NULL, "missing or invalid 'entry' string", 1);
    }
    size_t entry_raw_len = 0;
    const char *entry_raw = JS_ToCStringLen(pctx, &entry_raw_len, entry_val);
    char *entry_path = (entry_raw && entry_raw_len > 0) ? normalize_virtual_path(entry_raw) : NULL;
    if (entry_raw) JS_FreeCString(pctx, entry_raw);
    JS_FreeValue(pctx, entry_val);

    if (!entry_path || entry_raw_len == 0) {
        free(entry_path);
        JS_FreeValue(pctx, root);
        JS_FreeContext(pctx);
        JS_FreeRuntime(prt);
        return serialize_response(0, NULL, NULL, "'entry' must be a non-empty string", 1);
    }

    /* Extract mode (default: "run" -> module) */
    int is_module = 1;
    JSValue mode_val = JS_GetPropertyStr(pctx, root, "mode");
    if (!JS_IsUndefined(mode_val) && !JS_IsNull(mode_val)) {
        if (!JS_IsString(mode_val)) {
            JS_FreeValue(pctx, mode_val);
            free(entry_path);
            JS_FreeValue(pctx, root);
            JS_FreeContext(pctx);
            JS_FreeRuntime(prt);
            return serialize_response(0, NULL, NULL, "'mode' must be a string", 1);
        }
        const char *mode_s = JS_ToCString(pctx, mode_val);
        if (!mode_s) {
            JS_FreeValue(pctx, mode_val);
            free(entry_path);
            JS_FreeValue(pctx, root);
            JS_FreeContext(pctx);
            JS_FreeRuntime(prt);
            return serialize_response(0, NULL, NULL, "invalid 'mode'", 1);
        }
        if (strcmp(mode_s, "script") == 0) {
            is_module = 0;
        } else if (strcmp(mode_s, "run") == 0 || strcmp(mode_s, "module") == 0) {
            is_module = 1;
        } else {
            JS_FreeCString(pctx, mode_s);
            JS_FreeValue(pctx, mode_val);
            free(entry_path);
            JS_FreeValue(pctx, root);
            JS_FreeContext(pctx);
            JS_FreeRuntime(prt);
            return serialize_response(0, NULL, NULL, "unsupported 'mode' (expected 'run', 'module', or 'script')", 1);
        }
        JS_FreeCString(pctx, mode_s);
    }
    JS_FreeValue(pctx, mode_val);

    /* Extract memoryLimitBytes */
    size_t memory_limit = PLAYGROUND_DEFAULT_MEM_LIMIT;
    JSValue mem_val = JS_GetPropertyStr(pctx, root, "memoryLimitBytes");
    if (!JS_IsUndefined(mem_val) && !JS_IsNull(mem_val)) {
        double d = 0;
        if (!JS_IsNumber(mem_val) || JS_ToFloat64(pctx, &d, mem_val) < 0) {
            JS_FreeValue(pctx, mem_val);
            free(entry_path);
            JS_FreeValue(pctx, root);
            JS_FreeContext(pctx);
            JS_FreeRuntime(prt);
            return serialize_response(0, NULL, NULL, "'memoryLimitBytes' must be a number", 1);
        }
        memory_limit = clamp_size(d, PLAYGROUND_MIN_MEMORY_LIMIT, PLAYGROUND_MAX_MEMORY_LIMIT);
    }
    JS_FreeValue(pctx, mem_val);

    /* Extract interruptBudget */
    uint64_t interrupt_budget = PLAYGROUND_DEFAULT_INTERRUPT;
    JSValue intr_val = JS_GetPropertyStr(pctx, root, "interruptBudget");
    if (!JS_IsUndefined(intr_val) && !JS_IsNull(intr_val)) {
        double d = 0;
        if (!JS_IsNumber(intr_val) || JS_ToFloat64(pctx, &d, intr_val) < 0) {
            JS_FreeValue(pctx, intr_val);
            free(entry_path);
            JS_FreeValue(pctx, root);
            JS_FreeContext(pctx);
            JS_FreeRuntime(prt);
            return serialize_response(0, NULL, NULL, "'interruptBudget' must be a number", 1);
        }
        interrupt_budget = (uint64_t)clamp_size(d, PLAYGROUND_MIN_INTERRUPT, PLAYGROUND_MAX_INTERRUPT);
    }
    JS_FreeValue(pctx, intr_val);

    /* Extract files map */
    JSValue files_val = JS_GetPropertyStr(pctx, root, "files");
    if (!JS_IsObject(files_val) || JS_IsArray(files_val) || JS_IsNull(files_val)) {
        JS_FreeValue(pctx, files_val);
        free(entry_path);
        JS_FreeValue(pctx, root);
        JS_FreeContext(pctx);
        JS_FreeRuntime(prt);
        return serialize_response(0, NULL, NULL, "missing or invalid 'files' object", 1);
    }

    JSPropertyEnum *props = NULL;
    uint32_t prop_count = 0;
    if (JS_GetOwnPropertyNames(pctx, &props, &prop_count, files_val,
                               JS_GPN_STRING_MASK | JS_GPN_ENUM_ONLY) < 0) {
        JS_FreeValue(pctx, files_val);
        free(entry_path);
        JS_FreeValue(pctx, root);
        JS_FreeContext(pctx);
        JS_FreeRuntime(prt);
        return serialize_response(0, NULL, NULL, "failed to enumerate 'files'", 1);
    }

    if (prop_count > PLAYGROUND_MAX_FILES) {
        JS_FreePropertyEnum(pctx, props, prop_count);
        JS_FreeValue(pctx, files_val);
        free(entry_path);
        JS_FreeValue(pctx, root);
        JS_FreeContext(pctx);
        JS_FreeRuntime(prt);
        return serialize_response(0, NULL, NULL, "too many files (maximum 128)", 1);
    }

    VirtualFile *files = prop_count > 0
        ? (VirtualFile *)calloc(prop_count, sizeof(VirtualFile))
        : NULL;
    if (prop_count > 0 && !files) {
        JS_FreePropertyEnum(pctx, props, prop_count);
        JS_FreeValue(pctx, files_val);
        free(entry_path);
        JS_FreeValue(pctx, root);
        JS_FreeContext(pctx);
        JS_FreeRuntime(prt);
        return serialize_response(0, NULL, NULL, "out of memory allocating files table", 1);
    }

    size_t file_count = 0;
    int files_ok = 1;
    const char *files_err = NULL;

    for (uint32_t i = 0; i < prop_count; i++) {
        const char *k = JS_AtomToCString(pctx, props[i].atom);
        JSValue v = JS_GetProperty(pctx, files_val, props[i].atom);
        if (!k || !JS_IsString(v)) {
            if (k) JS_FreeCString(pctx, k);
            JS_FreeValue(pctx, v);
            files_ok = 0;
            files_err = "all values in 'files' must be strings";
            break;
        }
        size_t vlen = 0;
        const char *vs = JS_ToCStringLen(pctx, &vlen, v);
        if (!vs) {
            JS_FreeCString(pctx, k);
            JS_FreeValue(pctx, v);
            files_ok = 0;
            files_err = "failed to read file content";
            break;
        }
        files[file_count].path = normalize_virtual_path(k);
        files[file_count].content = dup_bytes(vs, vlen);
        files[file_count].content_len = vlen;
        file_count++;

        JS_FreeCString(pctx, vs);
        JS_FreeCString(pctx, k);
        JS_FreeValue(pctx, v);
    }

    JS_FreePropertyEnum(pctx, props, prop_count);
    JS_FreeValue(pctx, files_val);
    JS_FreeValue(pctx, root);
    JS_FreeContext(pctx);
    JS_FreeRuntime(prt);

    if (!files_ok) {
        free_virtual_files(files, file_count);
        free(entry_path);
        return serialize_response(0, NULL, NULL, files_err, 1);
    }

    /* Locate entry in virtual files */
    const VirtualFile *entry_file = NULL;
    for (size_t i = 0; i < file_count; i++) {
        if (strcmp(files[i].path, entry_path) == 0) {
            entry_file = &files[i];
            break;
        }
    }

    if (!entry_file) {
        PlaygroundState st;
        memset(&st, 0, sizeof(st));
        st.files = files;
        st.file_count = file_count;
        char err_msg[512];
        snprintf(err_msg, sizeof(err_msg), "entry file '%s' not found in 'files'", entry_path);
        size_t n = serialize_response(0, NULL, &st, err_msg, 1);
        free_virtual_files(files, file_count);
        free(entry_path);
        return n;
    }

    size_t res_len = execute_sandboxed(entry_path,
                                       entry_file->content,
                                       entry_file->content_len,
                                       is_module,
                                       files,
                                       file_count,
                                       memory_limit,
                                       interrupt_budget,
                                       1);

    free_virtual_files(files, file_count);
    free(entry_path);
    return res_len;
}
