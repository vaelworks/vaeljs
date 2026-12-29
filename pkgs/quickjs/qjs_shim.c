#include <stdint.h>
#include <stddef.h>
#include <stdlib.h>
#include <string.h>
#include <stdio.h>

#include "quickjs.h"

#define VAEL_QJS_OK             0
#define VAEL_QJS_ERR_INVALID   -1
#define VAEL_QJS_ERR_NOMEM     -2
#define VAEL_QJS_ERR_EXCEPTION -3
#define VAEL_QJS_ERR_PENDING   -4
#define VAEL_QJS_ERR_BUF_SMALL -5

#define VAEL_QJS_KIND_UNDEFINED 0
#define VAEL_QJS_KIND_NULL      1
#define VAEL_QJS_KIND_BOOL      2
#define VAEL_QJS_KIND_NUMBER    3
#define VAEL_QJS_KIND_STRING    4
#define VAEL_QJS_KIND_OBJECT    5
#define VAEL_QJS_KIND_FUNCTION  6
#define VAEL_QJS_KIND_SYMBOL    7
#define VAEL_QJS_KIND_BIGINT    8

typedef struct VaelQjsModuleEntry {
    char *name;
    char *source;
    size_t source_len;
} VaelQjsModuleEntry;

typedef struct VaelQjsRuntime {
    JSRuntime *rt;
    VaelQjsModuleEntry *modules;
    size_t module_count;
    size_t module_cap;
} VaelQjsRuntime;

static int write_bytes(const char *src, size_t src_len,
                       uint8_t *out, size_t out_cap, size_t *out_len) {
    if (out_len) {
        *out_len = src_len;
    }
    if (!out || out_cap == 0) {
        return src_len == 0 ? VAEL_QJS_OK : VAEL_QJS_ERR_BUF_SMALL;
    }
    if (src_len > out_cap) {
        memcpy(out, src, out_cap);
        return VAEL_QJS_ERR_BUF_SMALL;
    }
    if (src_len > 0) {
        memcpy(out, src, src_len);
    }
    return VAEL_QJS_OK;
}

static void write_err_cstr(const char *msg, uint8_t *err_buf, size_t err_cap, size_t *err_len) {
    if (!msg) msg = "unknown error";
    size_t n = strlen(msg);
    if (err_len) *err_len = n;
    if (err_buf && err_cap > 0) {
        size_t copy = n < err_cap ? n : err_cap;
        memcpy(err_buf, msg, copy);
    }
}

static void format_js_value_err(JSContext *ctx, JSValueConst exc,
                                uint8_t *err_buf, size_t err_cap, size_t *err_len) {
    const char *str = JS_ToCString(ctx, exc);
    if (!str) {
        write_err_cstr("JavaScript exception", err_buf, err_cap, err_len);
        return;
    }
    JSValue stack = JS_UNDEFINED;
    if (JS_IsError(exc)) {
        stack = JS_GetPropertyStr(ctx, exc, "stack");
    }
    if (!JS_IsUndefined(stack) && !JS_IsNull(stack) && !JS_IsException(stack)) {
        const char *stack_str = JS_ToCString(ctx, stack);
        if (stack_str && stack_str[0] != '\0') {
            size_t s1 = strlen(str);
            size_t s2 = strlen(stack_str);
            size_t total = s1 + 1 + s2;
            char *combined = (char *)malloc(total + 1);
            if (combined) {
                memcpy(combined, str, s1);
                combined[s1] = '\n';
                memcpy(combined + s1 + 1, stack_str, s2);
                combined[total] = '\0';
                write_err_cstr(combined, err_buf, err_cap, err_len);
                free(combined);
                JS_FreeCString(ctx, stack_str);
                JS_FreeValue(ctx, stack);
                JS_FreeCString(ctx, str);
                return;
            }
            JS_FreeCString(ctx, stack_str);
        } else if (stack_str) {
            JS_FreeCString(ctx, stack_str);
        }
    }
    JS_FreeValue(ctx, stack);
    write_err_cstr(str, err_buf, err_cap, err_len);
    JS_FreeCString(ctx, str);
}

static void format_pending_exception(JSContext *ctx,
                                     uint8_t *err_buf, size_t err_cap, size_t *err_len) {
    JSValue exc = JS_GetException(ctx);
    format_js_value_err(ctx, exc, err_buf, err_cap, err_len);
    JS_FreeValue(ctx, exc);
}

static uint32_t value_kind(JSContext *ctx, JSValueConst val) {
    if (JS_IsUndefined(val)) return VAEL_QJS_KIND_UNDEFINED;
    if (JS_IsNull(val)) return VAEL_QJS_KIND_NULL;
    if (JS_IsBool(val)) return VAEL_QJS_KIND_BOOL;
    if (JS_IsNumber(val)) return VAEL_QJS_KIND_NUMBER;
    if (JS_IsString(val)) return VAEL_QJS_KIND_STRING;
    if (JS_IsSymbol(val)) return VAEL_QJS_KIND_SYMBOL;
    if (JS_IsBigInt(val)) return VAEL_QJS_KIND_BIGINT;
    if (JS_IsFunction(ctx, val)) return VAEL_QJS_KIND_FUNCTION;
    return VAEL_QJS_KIND_OBJECT;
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

static char *vael_module_normalize(JSContext *ctx,
                                   const char *base_name,
                                   const char *name,
                                   void *opaque) {
    (void)opaque;
    if (name[0] != '.') {
        return js_strdup(ctx, name);
    }
    const char *slash = base_name ? strrchr(base_name, '/') : NULL;
    size_t dir_len = slash ? (size_t)(slash - base_name + 1) : 0;
    const char *rel = name;
    if (rel[0] == '.' && rel[1] == '/') {
        rel += 2;
    }
    size_t rel_len = strlen(rel);
    char *out = (char *)js_malloc(ctx, dir_len + rel_len + 1);
    if (!out) return NULL;
    if (dir_len > 0) {
        memcpy(out, base_name, dir_len);
    }
    memcpy(out + dir_len, rel, rel_len);
    out[dir_len + rel_len] = '\0';
    return out;
}

static JSModuleDef *vael_module_loader(JSContext *ctx,
                                       const char *module_name,
                                       void *opaque) {
    VaelQjsRuntime *vrt = (VaelQjsRuntime *)opaque;
    if (!vrt) {
        JS_ThrowReferenceError(ctx, "module loader unavailable for '%s'", module_name);
        return NULL;
    }
    for (size_t i = 0; i < vrt->module_count; i++) {
        if (strcmp(vrt->modules[i].name, module_name) == 0) {
            JSValue func_val = JS_Eval(
                ctx,
                vrt->modules[i].source,
                vrt->modules[i].source_len,
                module_name,
                JS_EVAL_TYPE_MODULE | JS_EVAL_FLAG_COMPILE_ONLY
            );
            if (JS_IsException(func_val)) {
                return NULL;
            }
            JSModuleDef *m = (JSModuleDef *)JS_VALUE_GET_PTR(func_val);
            JSValue meta = JS_GetImportMeta(ctx, m);
            if (!JS_IsException(meta)) {
                JS_SetPropertyStr(ctx, meta, "url", JS_NewString(ctx, module_name));
                JS_FreeValue(ctx, meta);
            }
            JS_FreeValue(ctx, func_val);
            return m;
        }
    }
    JS_ThrowReferenceError(ctx, "could not load module '%s'", module_name);
    return NULL;
}

static int drain_jobs(JSRuntime *rt, uint8_t *err_buf, size_t err_cap, size_t *err_len) {
    JSContext *job_ctx = NULL;
    for (;;) {
        int r = JS_ExecutePendingJob(rt, &job_ctx);
        if (r == 0) {
            return VAEL_QJS_OK;
        }
        if (r < 0) {
            if (job_ctx) {
                format_pending_exception(job_ctx, err_buf, err_cap, err_len);
            } else {
                write_err_cstr("exception in pending job", err_buf, err_cap, err_len);
            }
            return VAEL_QJS_ERR_EXCEPTION;
        }
    }
}

int32_t vael_qjs_version(uint8_t *out_buf, size_t out_cap, size_t *out_len) {
    const char *v = JS_GetVersion();
    if (!v) v = "unknown";
    return write_bytes(v, strlen(v), out_buf, out_cap, out_len);
}

void *vael_qjs_rt_new(void) {
    VaelQjsRuntime *vrt = (VaelQjsRuntime *)calloc(1, sizeof(VaelQjsRuntime));
    if (!vrt) return NULL;
    vrt->rt = JS_NewRuntime();
    if (!vrt->rt) {
        free(vrt);
        return NULL;
    }
    JS_SetModuleLoaderFunc(vrt->rt, vael_module_normalize, vael_module_loader, vrt);
    return vrt;
}

void vael_qjs_rt_clear_modules(void *rt_ptr) {
    VaelQjsRuntime *vrt = (VaelQjsRuntime *)rt_ptr;
    if (!vrt) return;
    for (size_t i = 0; i < vrt->module_count; i++) {
        free(vrt->modules[i].name);
        free(vrt->modules[i].source);
    }
    vrt->module_count = 0;
}

void vael_qjs_rt_free(void *rt_ptr) {
    VaelQjsRuntime *vrt = (VaelQjsRuntime *)rt_ptr;
    if (!vrt) return;
    if (vrt->rt) {
        JS_FreeRuntime(vrt->rt);
    }
    vael_qjs_rt_clear_modules(vrt);
    free(vrt->modules);
    free(vrt);
}

void vael_qjs_rt_set_memory_limit(void *rt_ptr, size_t limit) {
    VaelQjsRuntime *vrt = (VaelQjsRuntime *)rt_ptr;
    if (vrt && vrt->rt) JS_SetMemoryLimit(vrt->rt, limit);
}

void vael_qjs_rt_set_max_stack_size(void *rt_ptr, size_t stack_size) {
    VaelQjsRuntime *vrt = (VaelQjsRuntime *)rt_ptr;
    if (vrt && vrt->rt) JS_SetMaxStackSize(vrt->rt, stack_size);
}

void vael_qjs_rt_set_gc_threshold(void *rt_ptr, size_t threshold) {
    VaelQjsRuntime *vrt = (VaelQjsRuntime *)rt_ptr;
    if (vrt && vrt->rt) JS_SetGCThreshold(vrt->rt, threshold);
}

void vael_qjs_rt_run_gc(void *rt_ptr) {
    VaelQjsRuntime *vrt = (VaelQjsRuntime *)rt_ptr;
    if (vrt && vrt->rt) JS_RunGC(vrt->rt);
}

int32_t vael_qjs_rt_is_job_pending(void *rt_ptr) {
    VaelQjsRuntime *vrt = (VaelQjsRuntime *)rt_ptr;
    if (!vrt || !vrt->rt) return 0;
    return JS_IsJobPending(vrt->rt) ? 1 : 0;
}

int32_t vael_qjs_rt_execute_pending_job(void *rt_ptr,
                                        uint8_t *err_buf, size_t err_cap, size_t *err_len) {
    VaelQjsRuntime *vrt = (VaelQjsRuntime *)rt_ptr;
    if (!vrt || !vrt->rt) return VAEL_QJS_ERR_INVALID;
    JSContext *job_ctx = NULL;
    int r = JS_ExecutePendingJob(vrt->rt, &job_ctx);
    if (r < 0) {
        if (job_ctx) {
            format_pending_exception(job_ctx, err_buf, err_cap, err_len);
        } else {
            write_err_cstr("exception in pending job", err_buf, err_cap, err_len);
        }
        return VAEL_QJS_ERR_EXCEPTION;
    }
    return r;
}

int32_t vael_qjs_rt_register_module(void *rt_ptr,
                                    const uint8_t *name, size_t name_len,
                                    const uint8_t *src, size_t src_len) {
    VaelQjsRuntime *vrt = (VaelQjsRuntime *)rt_ptr;
    if (!vrt || !name || name_len == 0) return VAEL_QJS_ERR_INVALID;
    char *name_c = dup_cstr(name, name_len);
    char *src_c = dup_cstr(src, src_len);
    if (!name_c || !src_c) {
        free(name_c);
        free(src_c);
        return VAEL_QJS_ERR_NOMEM;
    }
    for (size_t i = 0; i < vrt->module_count; i++) {
        if (strcmp(vrt->modules[i].name, name_c) == 0) {
            free(name_c);
            free(vrt->modules[i].source);
            vrt->modules[i].source = src_c;
            vrt->modules[i].source_len = src_len;
            return VAEL_QJS_OK;
        }
    }
    if (vrt->module_count == vrt->module_cap) {
        size_t next_cap = vrt->module_cap == 0 ? 8 : vrt->module_cap * 2;
        VaelQjsModuleEntry *next = (VaelQjsModuleEntry *)realloc(
            vrt->modules, next_cap * sizeof(VaelQjsModuleEntry));
        if (!next) {
            free(name_c);
            free(src_c);
            return VAEL_QJS_ERR_NOMEM;
        }
        vrt->modules = next;
        vrt->module_cap = next_cap;
    }
    vrt->modules[vrt->module_count].name = name_c;
    vrt->modules[vrt->module_count].source = src_c;
    vrt->modules[vrt->module_count].source_len = src_len;
    vrt->module_count++;
    return VAEL_QJS_OK;
}

static JSValue vael_qjs_host_write(JSContext *ctx, JSValueConst this_val,
                                   int argc, JSValueConst *argv) {
    (void)this_val;
    int32_t stream = 1;
    if (argc >= 1) {
        JS_ToInt32(ctx, &stream, argv[0]);
    }
    if (argc >= 2) {
        size_t len = 0;
        const char *s = JS_ToCStringLen(ctx, &len, argv[1]);
        if (s) {
            FILE *fp = (stream == 2) ? stderr : stdout;
            if (len > 0) {
                fwrite(s, 1, len, fp);
            }
            fflush(fp);
            JS_FreeCString(ctx, s);
        }
    }
    return JS_UNDEFINED;
}

void *vael_qjs_ctx_new(void *rt_ptr) {
    VaelQjsRuntime *vrt = (VaelQjsRuntime *)rt_ptr;
    if (!vrt || !vrt->rt) return NULL;
    JSContext *ctx = JS_NewContext(vrt->rt);
    if (!ctx) return NULL;
    JSValue global = JS_GetGlobalObject(ctx);
    JS_SetPropertyStr(
        ctx, global, "__vael_write",
        JS_NewCFunction(ctx, vael_qjs_host_write, "__vael_write", 2));
    JS_FreeValue(ctx, global);
    return ctx;
}

void vael_qjs_ctx_free(void *ctx_ptr) {
    if (ctx_ptr) {
        JS_FreeContext((JSContext *)ctx_ptr);
    }
}

int32_t vael_qjs_eval_script(void *ctx_ptr,
                             const uint8_t *code, size_t code_len,
                             const uint8_t *filename, size_t filename_len,
                             uint8_t *out_buf, size_t out_cap, size_t *out_len,
                             uint32_t *out_kind,
                             uint8_t *err_buf, size_t err_cap, size_t *err_len) {
    JSContext *ctx = (JSContext *)ctx_ptr;
    if (!ctx) return VAEL_QJS_ERR_INVALID;
    char *code_c = dup_cstr(code, code_len);
    char *file_c = dup_cstr(filename && filename_len > 0 ? filename : (const uint8_t *)"<eval>",
                            filename && filename_len > 0 ? filename_len : 6);
    if (!code_c || !file_c) {
        free(code_c);
        free(file_c);
        return VAEL_QJS_ERR_NOMEM;
    }

    JSValue val = JS_Eval(ctx, code_c, code_len, file_c, JS_EVAL_TYPE_GLOBAL);
    free(code_c);
    free(file_c);

    if (JS_IsException(val)) {
        format_pending_exception(ctx, err_buf, err_cap, err_len);
        return VAEL_QJS_ERR_EXCEPTION;
    }

    int drain_rc = drain_jobs(JS_GetRuntime(ctx), err_buf, err_cap, err_len);
    if (drain_rc != VAEL_QJS_OK) {
        JS_FreeValue(ctx, val);
        return drain_rc;
    }

    if (out_kind) {
        *out_kind = value_kind(ctx, val);
    }
    size_t slen = 0;
    const char *s = JS_ToCStringLen(ctx, &slen, val);
    JS_FreeValue(ctx, val);
    if (!s) {
        format_pending_exception(ctx, err_buf, err_cap, err_len);
        return VAEL_QJS_ERR_EXCEPTION;
    }
    int rc = write_bytes(s, slen, out_buf, out_cap, out_len);
    JS_FreeCString(ctx, s);
    return rc;
}

int32_t vael_qjs_eval_json(void *ctx_ptr,
                           const uint8_t *code, size_t code_len,
                           const uint8_t *filename, size_t filename_len,
                           uint8_t *out_buf, size_t out_cap, size_t *out_len,
                           uint8_t *err_buf, size_t err_cap, size_t *err_len) {
    JSContext *ctx = (JSContext *)ctx_ptr;
    if (!ctx) return VAEL_QJS_ERR_INVALID;
    char *code_c = dup_cstr(code, code_len);
    char *file_c = dup_cstr(filename && filename_len > 0 ? filename : (const uint8_t *)"<eval>",
                            filename && filename_len > 0 ? filename_len : 6);
    if (!code_c || !file_c) {
        free(code_c);
        free(file_c);
        return VAEL_QJS_ERR_NOMEM;
    }

    JSValue val = JS_Eval(ctx, code_c, code_len, file_c, JS_EVAL_TYPE_GLOBAL);
    free(code_c);
    free(file_c);

    if (JS_IsException(val)) {
        format_pending_exception(ctx, err_buf, err_cap, err_len);
        return VAEL_QJS_ERR_EXCEPTION;
    }

    int drain_rc = drain_jobs(JS_GetRuntime(ctx), err_buf, err_cap, err_len);
    if (drain_rc != VAEL_QJS_OK) {
        JS_FreeValue(ctx, val);
        return drain_rc;
    }

    JSValue json_val = JS_JSONStringify(ctx, val, JS_UNDEFINED, JS_UNDEFINED);
    JS_FreeValue(ctx, val);
    if (JS_IsException(json_val)) {
        format_pending_exception(ctx, err_buf, err_cap, err_len);
        return VAEL_QJS_ERR_EXCEPTION;
    }
    if (JS_IsUndefined(json_val)) {
        JS_FreeValue(ctx, json_val);
        return write_bytes("undefined", 9, out_buf, out_cap, out_len);
    }
    size_t slen = 0;
    const char *s = JS_ToCStringLen(ctx, &slen, json_val);
    JS_FreeValue(ctx, json_val);
    if (!s) {
        format_pending_exception(ctx, err_buf, err_cap, err_len);
        return VAEL_QJS_ERR_EXCEPTION;
    }
    int rc = write_bytes(s, slen, out_buf, out_cap, out_len);
    JS_FreeCString(ctx, s);
    return rc;
}

/* ---- Safe module-namespace serialization helpers ---- */

/* Growable byte buffer used by the fallback namespace serializer. */
typedef struct VaelStrBuf {
    char *data;
    size_t len;
    size_t cap;
} VaelStrBuf;

static int strbuf_append_bytes(VaelStrBuf *buf, const char *src, size_t src_len) {
    if (src_len == 0) return 0;
    if (src_len > SIZE_MAX - buf->len) return -1;
    size_t needed = buf->len + src_len;
    if (needed > buf->cap) {
        size_t new_cap = buf->cap ? buf->cap : 64;
        while (new_cap < needed) {
            if (new_cap <= SIZE_MAX / 2) new_cap *= 2;
            else new_cap = needed;
        }
        char *new_data = (char *)realloc(buf->data, new_cap);
        if (!new_data) return -1;
        buf->data = new_data;
        buf->cap = new_cap;
    }
    memcpy(buf->data + buf->len, src, src_len);
    buf->len += src_len;
    return 0;
}

static int strbuf_append_cstr(VaelStrBuf *buf, const char *src) {
    return strbuf_append_bytes(buf, src, strlen(src));
}

/* Appends `src[0..src_len]` (UTF-8 bytes from `JS_ToCStringLen`) as a
 * JSON string literal, escaping quotes, backslashes and control chars. */
static int strbuf_append_json_string(VaelStrBuf *buf, const char *src, size_t src_len) {
    static const char hex[] = "0123456789abcdef";
    if (strbuf_append_bytes(buf, "\"", 1) < 0) return -1;
    for (size_t i = 0; i < src_len; i++) {
        unsigned char c = (unsigned char)src[i];
        char esc[6];
        const char *frag = NULL;
        size_t frag_len = 0;
        /* 3-byte WTF-8 lone surrogate (ED A0..BF 80..BF): emit as
         * \\ud8xx-\\udfxx instead of raw invalid UTF-8 bytes. */
        if (c == 0xED && i + 2 < src_len) {
            unsigned char c1 = (unsigned char)src[i + 1];
            unsigned char c2 = (unsigned char)src[i + 2];
            if (c1 >= 0xA0 && c1 <= 0xBF && c2 >= 0x80 && c2 <= 0xBF) {
                unsigned cp = ((unsigned)(c & 0x0F) << 12) |
                              ((unsigned)(c1 & 0x3F) << 6) |
                              (unsigned)(c2 & 0x3F);
                esc[0] = '\\'; esc[1] = 'u';
                esc[2] = hex[(cp >> 12) & 0xF];
                esc[3] = hex[(cp >> 8) & 0xF];
                esc[4] = hex[(cp >> 4) & 0xF];
                esc[5] = hex[cp & 0xF];
                if (strbuf_append_bytes(buf, esc, 6) < 0) return -1;
                i += 2;
                continue;
            }
        }
        switch (c) {
            case '"': frag = "\\\""; frag_len = 2; break;
            case '\\': frag = "\\\\"; frag_len = 2; break;
            case '\n': frag = "\\n"; frag_len = 2; break;
            case '\r': frag = "\\r"; frag_len = 2; break;
            case '\t': frag = "\\t"; frag_len = 2; break;
            case '\b': frag = "\\b"; frag_len = 2; break;
            case '\f': frag = "\\f"; frag_len = 2; break;
            default:
                if (c < 0x20) {
                    esc[0] = '\\'; esc[1] = 'u'; esc[2] = '0'; esc[3] = '0';
                    esc[4] = hex[(c >> 4) & 0xF];
                    esc[5] = hex[c & 0xF];
                    frag = esc; frag_len = 6;
                } else {
                    frag = src + i; frag_len = 1;
                }
                break;
        }
        if (strbuf_append_bytes(buf, frag, frag_len) < 0) return -1;
    }
    return strbuf_append_bytes(buf, "\"", 1);
}

/* Clears and frees any pending JS exception. */
static void clear_pending_exception(JSContext *ctx) {
    JSValue exc = JS_GetException(ctx);
    JS_FreeValue(ctx, exc);
}

/* Returns 1 if `0` exists as an own property on `Array.prototype` or
 * `Object.prototype` (the classic poison that trips JS_JSONStringify's
 * internal cycle-stack array), else 0. Any exception raised while
 * probing is cleared so callers can restore their own saved exception. */
static int has_proto_index0_poison(JSContext *ctx) {
    static const char *const proto_names[2] = { "Array", "Object" };
    JSAtom atom_0 = JS_NewAtomUInt32(ctx, 0);
    if (atom_0 == JS_ATOM_NULL) {
        if (JS_HasException(ctx)) clear_pending_exception(ctx);
        return 0;
    }
    int poison = 0;
    JSValue global = JS_GetGlobalObject(ctx);
    if (JS_IsException(global)) {
        if (JS_HasException(ctx)) clear_pending_exception(ctx);
        JS_FreeAtom(ctx, atom_0);
        return 0;
    }
    for (int pi = 0; pi < 2 && !poison; pi++) {
        JSValue ctor = JS_GetPropertyStr(ctx, global, proto_names[pi]);
        if (JS_IsException(ctor)) {
            if (JS_HasException(ctx)) clear_pending_exception(ctx);
            continue;
        }
        if (!JS_IsObject(ctor)) {
            JS_FreeValue(ctx, ctor);
            continue;
        }
        JSValue proto = JS_GetPropertyStr(ctx, ctor, "prototype");
        JS_FreeValue(ctx, ctor);
        if (JS_IsException(proto)) {
            if (JS_HasException(ctx)) clear_pending_exception(ctx);
            continue;
        }
        if (!JS_IsObject(proto)) {
            JS_FreeValue(ctx, proto);
            continue;
        }
        JSPropertyDescriptor desc;
        int rc = JS_GetOwnProperty(ctx, &desc, proto, atom_0);
        JS_FreeValue(ctx, proto);
        if (rc > 0) {
            poison = 1;
            JS_FreeValue(ctx, desc.getter);
            JS_FreeValue(ctx, desc.setter);
            JS_FreeValue(ctx, desc.value);
        } else if (rc < 0) {
            if (JS_HasException(ctx)) clear_pending_exception(ctx);
        }
    }
    JS_FreeValue(ctx, global);
    JS_FreeAtom(ctx, atom_0);
    return poison;
}

/* Serializes the own enumerable string properties of `ns` (given by
 * `props`/`prop_count`) as a JSON object without invoking any
 * `Array.prototype` machinery — unlike `JS_JSONStringify`, whose
 * internal cycle-stack array trips throwing setters installed on
 * `Array.prototype[0]`. Only primitive values are emitted (matching
 * `JSON.stringify` for those); undefined, function, symbol, bigint and
 * object values are omitted. Caller retains ownership of `props` and
 * `ns` and must free them. */
static int32_t serialize_module_ns_fallback(JSContext *ctx, JSValue ns,
                                            JSPropertyEnum *props,
                                            uint32_t prop_count,
                                            uint8_t *out_buf, size_t out_cap,
                                            size_t *out_len,
                                            uint8_t *err_buf, size_t err_cap,
                                            size_t *err_len) {
    VaelStrBuf buf = { NULL, 0, 0 };
    if (strbuf_append_bytes(&buf, "{", 1) < 0) {
        free(buf.data);
        return VAEL_QJS_ERR_NOMEM;
    }
    int first = 1;
    for (uint32_t i = 0; i < prop_count; i++) {
        size_t key_len = 0;
        const char *key = JS_AtomToCStringLen(ctx, &key_len, props[i].atom);
        if (!key) {
            if (JS_HasException(ctx)) clear_pending_exception(ctx);
            free(buf.data);
            return VAEL_QJS_ERR_NOMEM;
        }
        JSValue val = JS_GetProperty(ctx, ns, props[i].atom);
        if (JS_IsException(val)) {
            JS_FreeCString(ctx, key);
            free(buf.data);
            format_pending_exception(ctx, err_buf, err_cap, err_len);
            return VAEL_QJS_ERR_EXCEPTION;
        }
        VaelStrBuf vbuf = { NULL, 0, 0 };
        int include = 0;
        int oom = 0;
        if (JS_IsNull(val)) {
            if (strbuf_append_cstr(&vbuf, "null") == 0) include = 1;
            else oom = 1;
        } else if (JS_IsBool(val)) {
            int b = JS_ToBool(ctx, val);
            if (b >= 0) {
                if (strbuf_append_cstr(&vbuf, b ? "true" : "false") == 0) include = 1;
                else oom = 1;
            } else {
                if (JS_HasException(ctx)) clear_pending_exception(ctx);
                oom = 1;
            }
        } else if (JS_IsNumber(val)) {
            double d = 0.0;
            if (JS_ToFloat64(ctx, &d, val) < 0) {
                if (JS_HasException(ctx)) clear_pending_exception(ctx);
                oom = 1;
            } else if (d != d || d > 1.7976931348623157e308 || d < -1.7976931348623157e308) {
                /* NaN / Infinity serialize as null, like JSON.stringify. */
                if (strbuf_append_cstr(&vbuf, "null") == 0) include = 1;
                else oom = 1;
            } else {
                size_t nlen = 0;
                const char *nstr = JS_ToCStringLen(ctx, &nlen, val);
                if (!nstr) {
                    if (JS_HasException(ctx)) clear_pending_exception(ctx);
                    oom = 1;
                } else {
                    if (strbuf_append_bytes(&vbuf, nstr, nlen) == 0) include = 1;
                    else oom = 1;
                    JS_FreeCString(ctx, nstr);
                }
            }
        } else if (JS_IsString(val)) {
            size_t slen2 = 0;
            const char *sval = JS_ToCStringLen(ctx, &slen2, val);
            if (!sval) {
                if (JS_HasException(ctx)) clear_pending_exception(ctx);
                oom = 1;
            } else {
                if (strbuf_append_json_string(&vbuf, sval, slen2) == 0) include = 1;
                else oom = 1;
                JS_FreeCString(ctx, sval);
            }
        } else {
            /* undefined, function, symbol, bigint, object: omit. */
            include = 0;
        }
        JS_FreeValue(ctx, val);
        if (oom) {
            free(vbuf.data);
            JS_FreeCString(ctx, key);
            free(buf.data);
            return VAEL_QJS_ERR_NOMEM;
        }
        if (!include) {
            free(vbuf.data);
            JS_FreeCString(ctx, key);
            continue;
        }
        int append_rc = 0;
        if (!first) append_rc = strbuf_append_bytes(&buf, ",", 1);
        if (append_rc == 0) append_rc = strbuf_append_json_string(&buf, key, key_len);
        if (append_rc == 0) append_rc = strbuf_append_bytes(&buf, ":", 1);
        JS_FreeCString(ctx, key);
        if (append_rc == 0 && vbuf.len > 0) append_rc = strbuf_append_bytes(&buf, vbuf.data, vbuf.len);
        free(vbuf.data);
        if (append_rc < 0) {
            free(buf.data);
            return VAEL_QJS_ERR_NOMEM;
        }
        first = 0;
    }
    if (strbuf_append_bytes(&buf, "}", 1) < 0) {
        free(buf.data);
        return VAEL_QJS_ERR_NOMEM;
    }
    int rc = write_bytes(buf.data ? buf.data : "{}", buf.len,
                         out_buf, out_cap, out_len);
    free(buf.data);
    return rc;
}

int32_t vael_qjs_eval_module(void *ctx_ptr,
                             const uint8_t *code, size_t code_len,
                             const uint8_t *filename, size_t filename_len,
                             uint8_t *out_buf, size_t out_cap, size_t *out_len,
                             uint8_t *err_buf, size_t err_cap, size_t *err_len) {
    JSContext *ctx = (JSContext *)ctx_ptr;
    if (!ctx) return VAEL_QJS_ERR_INVALID;
    char *code_c = dup_cstr(code, code_len);
    char *file_c = dup_cstr(filename && filename_len > 0 ? filename : (const uint8_t *)"<module>",
                            filename && filename_len > 0 ? filename_len : 8);
    if (!code_c || !file_c) {
        free(code_c);
        free(file_c);
        return VAEL_QJS_ERR_NOMEM;
    }

    JSValue func_val = JS_Eval(
        ctx, code_c, code_len, file_c,
        JS_EVAL_TYPE_MODULE | JS_EVAL_FLAG_COMPILE_ONLY
    );
    free(code_c);
    free(file_c);

    if (JS_IsException(func_val)) {
        format_pending_exception(ctx, err_buf, err_cap, err_len);
        return VAEL_QJS_ERR_EXCEPTION;
    }

    if (JS_ResolveModule(ctx, func_val) < 0) {
        JS_FreeValue(ctx, func_val);
        format_pending_exception(ctx, err_buf, err_cap, err_len);
        return VAEL_QJS_ERR_EXCEPTION;
    }

    JSModuleDef *mod = (JSModuleDef *)JS_VALUE_GET_PTR(func_val);
    JSValue meta = JS_GetImportMeta(ctx, mod);
    if (!JS_IsException(meta)) {
        const char *u = (filename && filename_len > 0) ? (const char *)filename : "<module>";
        size_t ulen = (filename && filename_len > 0) ? filename_len : 8;
        JS_SetPropertyStr(ctx, meta, "url", JS_NewStringLen(ctx, u, ulen));
        JS_FreeValue(ctx, meta);
    }
    JSValue eval_res = JS_EvalFunction(ctx, func_val);
    if (JS_IsException(eval_res)) {
        format_pending_exception(ctx, err_buf, err_cap, err_len);
        return VAEL_QJS_ERR_EXCEPTION;
    }

    int drain_rc = drain_jobs(JS_GetRuntime(ctx), err_buf, err_cap, err_len);
    if (drain_rc != VAEL_QJS_OK) {
        JS_FreeValue(ctx, eval_res);
        return drain_rc;
    }

    JSPromiseStateEnum state = JS_PromiseState(ctx, eval_res);
    if (state == JS_PROMISE_REJECTED) {
        JSValue reason = JS_PromiseResult(ctx, eval_res);
        format_js_value_err(ctx, reason, err_buf, err_cap, err_len);
        JS_FreeValue(ctx, reason);
        JS_FreeValue(ctx, eval_res);
        return VAEL_QJS_ERR_EXCEPTION;
    }
    if (state == JS_PROMISE_PENDING) {
        JS_FreeValue(ctx, eval_res);
        write_err_cstr("top-level await promise remained pending", err_buf, err_cap, err_len);
        return VAEL_QJS_ERR_PENDING;
    }
    JS_FreeValue(ctx, eval_res);

    /* Serialize the module's namespace exports as JSON for the caller. */
    JSValue ns = JS_GetModuleNamespace(ctx, mod);
    if (JS_IsException(ns)) {
        format_pending_exception(ctx, err_buf, err_cap, err_len);
        return VAEL_QJS_ERR_EXCEPTION;
    }
    /* A namespace with no enumerable string exports serializes as "{}"
     * without calling JS_JSONStringify, which would allocate an array
     * (invoking a possibly-poisoned `Array.prototype[0]` setter) even
     * for the empty case. */
    JSPropertyEnum *props = NULL;
    uint32_t prop_count = 0;
    if (JS_GetOwnPropertyNames(ctx, &props, &prop_count, ns,
                               JS_GPN_STRING_MASK | JS_GPN_ENUM_ONLY) < 0) {
        JS_FreeValue(ctx, ns);
        format_pending_exception(ctx, err_buf, err_cap, err_len);
        return VAEL_QJS_ERR_EXCEPTION;
    } else if (prop_count == 0) {
        JS_FreePropertyEnum(ctx, props, prop_count);
        JS_FreeValue(ctx, ns);
        return write_bytes("{}", 2, out_buf, out_cap, out_len);
    }
    JSValue json_val = JS_JSONStringify(ctx, ns, JS_UNDEFINED, JS_UNDEFINED);
    if (JS_IsException(json_val)) {
        /* e.g. a throwing setter on `Array.prototype[0]` trips
         * JS_JSONStringify's internal cycle-stack array. Only clear
         * the exception and serialize the namespace safely in C when
         * such prototype poison is actually present; otherwise (e.g.
         * a bigint export) propagate the original exception instead
         * of swallowing it. Stash the exception so the poison probe
         * runs with no pending exception, then free it (poisoned) or
         * rethrow it (not poisoned) accordingly. */
        JSValue saved_exc = JS_GetException(ctx);
        if (has_proto_index0_poison(ctx)) {
            JS_FreeValue(ctx, saved_exc);
            int32_t fb_rc = serialize_module_ns_fallback(ctx, ns, props, prop_count,
                                                         out_buf, out_cap, out_len,
                                                         err_buf, err_cap, err_len);
            JS_FreePropertyEnum(ctx, props, prop_count);
            JS_FreeValue(ctx, ns);
            return fb_rc;
        }
        JS_Throw(ctx, saved_exc);
        JS_FreePropertyEnum(ctx, props, prop_count);
        JS_FreeValue(ctx, ns);
        format_pending_exception(ctx, err_buf, err_cap, err_len);
        return VAEL_QJS_ERR_EXCEPTION;
    }
    JS_FreePropertyEnum(ctx, props, prop_count);
    JS_FreeValue(ctx, ns);
    size_t slen = 0;
    const char *s = JS_ToCStringLen(ctx, &slen, json_val);
    JS_FreeValue(ctx, json_val);
    if (!s) {
        return write_bytes("{}", 2, out_buf, out_cap, out_len);
    }
    int rc = write_bytes(s, slen, out_buf, out_cap, out_len);
    JS_FreeCString(ctx, s);
    return rc;
}

int32_t vael_qjs_get_global_str(void *ctx_ptr,
                                const uint8_t *name, size_t name_len,
                                uint8_t *out_buf, size_t out_cap, size_t *out_len,
                                uint32_t *out_kind,
                                uint8_t *err_buf, size_t err_cap, size_t *err_len) {
    JSContext *ctx = (JSContext *)ctx_ptr;
    if (!ctx || !name || name_len == 0) return VAEL_QJS_ERR_INVALID;
    char *name_c = dup_cstr(name, name_len);
    if (!name_c) return VAEL_QJS_ERR_NOMEM;

    JSValue global = JS_GetGlobalObject(ctx);
    JSValue val = JS_GetPropertyStr(ctx, global, name_c);
    JS_FreeValue(ctx, global);
    free(name_c);

    if (JS_IsException(val)) {
        format_pending_exception(ctx, err_buf, err_cap, err_len);
        return VAEL_QJS_ERR_EXCEPTION;
    }
    if (out_kind) *out_kind = value_kind(ctx, val);
    size_t slen = 0;
    const char *s = JS_ToCStringLen(ctx, &slen, val);
    JS_FreeValue(ctx, val);
    if (!s) {
        format_pending_exception(ctx, err_buf, err_cap, err_len);
        return VAEL_QJS_ERR_EXCEPTION;
    }
    int rc = write_bytes(s, slen, out_buf, out_cap, out_len);
    JS_FreeCString(ctx, s);
    return rc;
}

int32_t vael_qjs_set_global_str(void *ctx_ptr,
                                const uint8_t *name, size_t name_len,
                                const uint8_t *val, size_t val_len,
                                uint8_t *err_buf, size_t err_cap, size_t *err_len) {
    JSContext *ctx = (JSContext *)ctx_ptr;
    if (!ctx || !name || name_len == 0) return VAEL_QJS_ERR_INVALID;
    char *name_c = dup_cstr(name, name_len);
    if (!name_c) return VAEL_QJS_ERR_NOMEM;

    JSValue global = JS_GetGlobalObject(ctx);
    JSValue js_val = JS_NewStringLen(ctx, (const char *)(val ? val : (const uint8_t *)""), val_len);
    int r = JS_SetPropertyStr(ctx, global, name_c, js_val);
    JS_FreeValue(ctx, global);
    free(name_c);
    if (r < 0) {
        format_pending_exception(ctx, err_buf, err_cap, err_len);
        return VAEL_QJS_ERR_EXCEPTION;
    }
    return VAEL_QJS_OK;
}

int32_t vael_qjs_set_global_f64(void *ctx_ptr,
                                const uint8_t *name, size_t name_len,
                                double val,
                                uint8_t *err_buf, size_t err_cap, size_t *err_len) {
    JSContext *ctx = (JSContext *)ctx_ptr;
    if (!ctx || !name || name_len == 0) return VAEL_QJS_ERR_INVALID;
    char *name_c = dup_cstr(name, name_len);
    if (!name_c) return VAEL_QJS_ERR_NOMEM;

    JSValue global = JS_GetGlobalObject(ctx);
    int r = JS_SetPropertyStr(ctx, global, name_c, JS_NewFloat64(ctx, val));
    JS_FreeValue(ctx, global);
    free(name_c);
    if (r < 0) {
        format_pending_exception(ctx, err_buf, err_cap, err_len);
        return VAEL_QJS_ERR_EXCEPTION;
    }
    return VAEL_QJS_OK;
}

int32_t vael_qjs_set_global_bool(void *ctx_ptr,
                                 const uint8_t *name, size_t name_len,
                                 uint32_t val,
                                 uint8_t *err_buf, size_t err_cap, size_t *err_len) {
    JSContext *ctx = (JSContext *)ctx_ptr;
    if (!ctx || !name || name_len == 0) return VAEL_QJS_ERR_INVALID;
    char *name_c = dup_cstr(name, name_len);
    if (!name_c) return VAEL_QJS_ERR_NOMEM;

    JSValue global = JS_GetGlobalObject(ctx);
    int r = JS_SetPropertyStr(ctx, global, name_c, JS_NewBool(ctx, val != 0));
    JS_FreeValue(ctx, global);
    free(name_c);
    if (r < 0) {
        format_pending_exception(ctx, err_buf, err_cap, err_len);
        return VAEL_QJS_ERR_EXCEPTION;
    }
    return VAEL_QJS_OK;
}

int32_t vael_qjs_set_global_json(void *ctx_ptr,
                                 const uint8_t *name, size_t name_len,
                                 const uint8_t *json, size_t json_len,
                                 uint8_t *err_buf, size_t err_cap, size_t *err_len) {
    JSContext *ctx = (JSContext *)ctx_ptr;
    if (!ctx || !name || name_len == 0 || !json) return VAEL_QJS_ERR_INVALID;
    char *name_c = dup_cstr(name, name_len);
    char *json_c = dup_cstr(json, json_len);
    if (!name_c || !json_c) {
        free(name_c);
        free(json_c);
        return VAEL_QJS_ERR_NOMEM;
    }

    JSValue parsed = JS_ParseJSON(ctx, json_c, json_len, "<json>");
    free(json_c);
    if (JS_IsException(parsed)) {
        free(name_c);
        format_pending_exception(ctx, err_buf, err_cap, err_len);
        return VAEL_QJS_ERR_EXCEPTION;
    }

    JSValue global = JS_GetGlobalObject(ctx);
    int r = JS_SetPropertyStr(ctx, global, name_c, parsed);
    JS_FreeValue(ctx, global);
    free(name_c);
    if (r < 0) {
        format_pending_exception(ctx, err_buf, err_cap, err_len);
        return VAEL_QJS_ERR_EXCEPTION;
    }
    return VAEL_QJS_OK;
}

int32_t vael_qjs_compile_bytecode(void *ctx_ptr,
                                  const uint8_t *code, size_t code_len,
                                  const uint8_t *filename, size_t filename_len,
                                  uint32_t is_module,
                                  uint8_t *out_buf, size_t out_cap, size_t *out_len,
                                  uint8_t *err_buf, size_t err_cap, size_t *err_len) {
    JSContext *ctx = (JSContext *)ctx_ptr;
    if (!ctx) return VAEL_QJS_ERR_INVALID;
    char *code_c = dup_cstr(code, code_len);
    char *file_c = dup_cstr(filename && filename_len > 0 ? filename : (const uint8_t *)"<bc>",
                            filename && filename_len > 0 ? filename_len : 4);
    if (!code_c || !file_c) {
        free(code_c);
        free(file_c);
        return VAEL_QJS_ERR_NOMEM;
    }

    int eval_flags = (is_module ? JS_EVAL_TYPE_MODULE : JS_EVAL_TYPE_GLOBAL) | JS_EVAL_FLAG_COMPILE_ONLY;
    JSValue obj = JS_Eval(ctx, code_c, code_len, file_c, eval_flags);
    free(code_c);
    free(file_c);
    if (JS_IsException(obj)) {
        format_pending_exception(ctx, err_buf, err_cap, err_len);
        return VAEL_QJS_ERR_EXCEPTION;
    }

    size_t bc_len = 0;
    uint8_t *bc = JS_WriteObject(ctx, &bc_len, obj, JS_WRITE_OBJ_BYTECODE);
    JS_FreeValue(ctx, obj);
    if (!bc) {
        format_pending_exception(ctx, err_buf, err_cap, err_len);
        return VAEL_QJS_ERR_EXCEPTION;
    }
    int rc = write_bytes((const char *)bc, bc_len, out_buf, out_cap, out_len);
    js_free(ctx, bc);
    return rc;
}

int32_t vael_qjs_eval_bytecode(void *ctx_ptr,
                               const uint8_t *bc, size_t bc_len,
                               uint8_t *out_buf, size_t out_cap, size_t *out_len,
                               uint8_t *err_buf, size_t err_cap, size_t *err_len) {
    JSContext *ctx = (JSContext *)ctx_ptr;
    if (!ctx || !bc || bc_len == 0) return VAEL_QJS_ERR_INVALID;

    JSValue obj = JS_ReadObject(ctx, bc, bc_len, JS_READ_OBJ_BYTECODE);
    if (JS_IsException(obj)) {
        format_pending_exception(ctx, err_buf, err_cap, err_len);
        return VAEL_QJS_ERR_EXCEPTION;
    }

    if (JS_VALUE_GET_TAG(obj) == JS_TAG_MODULE) {
        if (JS_ResolveModule(ctx, obj) < 0) {
            JS_FreeValue(ctx, obj);
            format_pending_exception(ctx, err_buf, err_cap, err_len);
            return VAEL_QJS_ERR_EXCEPTION;
        }
    }

    JSValue val = JS_EvalFunction(ctx, obj);
    if (JS_IsException(val)) {
        format_pending_exception(ctx, err_buf, err_cap, err_len);
        return VAEL_QJS_ERR_EXCEPTION;
    }

    int drain_rc = drain_jobs(JS_GetRuntime(ctx), err_buf, err_cap, err_len);
    if (drain_rc != VAEL_QJS_OK) {
        JS_FreeValue(ctx, val);
        return drain_rc;
    }

    JSPromiseStateEnum state = JS_PromiseState(ctx, val);
    if (state == JS_PROMISE_REJECTED) {
        JSValue reason = JS_PromiseResult(ctx, val);
        format_js_value_err(ctx, reason, err_buf, err_cap, err_len);
        JS_FreeValue(ctx, reason);
        JS_FreeValue(ctx, val);
        return VAEL_QJS_ERR_EXCEPTION;
    }
    if (state == JS_PROMISE_PENDING) {
        JS_FreeValue(ctx, val);
        write_err_cstr("bytecode promise remained pending", err_buf, err_cap, err_len);
        return VAEL_QJS_ERR_PENDING;
    }

    size_t slen = 0;
    const char *s = JS_ToCStringLen(ctx, &slen, val);
    JS_FreeValue(ctx, val);
    if (!s) {
        format_pending_exception(ctx, err_buf, err_cap, err_len);
        return VAEL_QJS_ERR_EXCEPTION;
    }
    int rc = write_bytes(s, slen, out_buf, out_cap, out_len);
    JS_FreeCString(ctx, s);
    return rc;
}

/* --- Typed Value handle & host callback bridge --- */

typedef struct VaelQjsVal {
    JSContext *ctx;
    JSValue val;
} VaelQjsVal;

static void *box_js_val(JSContext *ctx, JSValue v);

typedef struct VaelQjsCallInfo {
    JSContext *ctx;
    int argc;
    JSValueConst *argv;
    JSValue ret_val;
    int has_ret;
    int has_err;
    char err_msg[512];
} VaelQjsCallInfo;

typedef int32_t (*VaelQjsHostCallback)(uint64_t callback_id, void *call_info);

uint64_t vael_qjs_call_argc(void *info_ptr) {
    VaelQjsCallInfo *info = (VaelQjsCallInfo *)info_ptr;
    return (info && info->argc > 0) ? (uint64_t)info->argc : 0;
}

void *vael_qjs_call_arg(void *info_ptr, uint32_t index) {
    VaelQjsCallInfo *info = (VaelQjsCallInfo *)info_ptr;
    if (!info || (int)index >= info->argc) return NULL;
    return box_js_val(info->ctx, JS_DupValue(info->ctx, info->argv[index]));
}

void *vael_qjs_call_ctx(void *info_ptr) {
    VaelQjsCallInfo *info = (VaelQjsCallInfo *)info_ptr;
    return info ? (void *)info->ctx : NULL;
}

void *vael_qjs_call_new_uint8_array_ptr(void *info_ptr, uint64_t data_ptr, size_t len) {
    VaelQjsCallInfo *info = (VaelQjsCallInfo *)info_ptr;
    if (!info || !info->ctx) return NULL;
    if (len > 0 && data_ptr == 0) return NULL;
    JSValue arr = JS_NewUint8ArrayCopy(info->ctx, data_ptr ? (const uint8_t *)(uintptr_t)data_ptr : (const uint8_t *)"", len);
    if (JS_IsException(arr)) return NULL;
    return box_js_val(info->ctx, arr);
}

void vael_qjs_call_set_return(void *info_ptr, void *val_ptr) {
    VaelQjsCallInfo *info = (VaelQjsCallInfo *)info_ptr;
    VaelQjsVal *v = (VaelQjsVal *)val_ptr;
    if (!info || !v) return;
    if (info->has_ret) {
        JS_FreeValue(info->ctx, info->ret_val);
    }
    info->ret_val = JS_DupValue(info->ctx, v->val);
    info->has_ret = 1;
}

void vael_qjs_call_set_error(void *info_ptr, const uint8_t *msg, size_t msg_len) {
    VaelQjsCallInfo *info = (VaelQjsCallInfo *)info_ptr;
    if (!info) return;
    size_t copy = msg_len < sizeof(info->err_msg) - 1 ? msg_len : sizeof(info->err_msg) - 1;
    if (copy > 0 && msg) {
        memcpy(info->err_msg, msg, copy);
    }
    info->err_msg[copy] = '\0';
    info->has_err = 1;
}

static void *box_js_val(JSContext *ctx, JSValue v) {
    VaelQjsVal *box = (VaelQjsVal *)malloc(sizeof(VaelQjsVal));
    if (!box) {
        JS_FreeValue(ctx, v);
        return NULL;
    }
    box->ctx = ctx;
    box->val = v;
    return box;
}

void vael_qjs_val_free(void *val_ptr) {
    VaelQjsVal *box = (VaelQjsVal *)val_ptr;
    if (!box) return;
    JS_FreeValue(box->ctx, box->val);
    free(box);
}

void *vael_qjs_val_undefined(void *ctx_ptr) {
    return ctx_ptr ? box_js_val((JSContext *)ctx_ptr, JS_UNDEFINED) : NULL;
}

void *vael_qjs_val_null(void *ctx_ptr) {
    return ctx_ptr ? box_js_val((JSContext *)ctx_ptr, JS_NULL) : NULL;
}

void *vael_qjs_val_bool(void *ctx_ptr, uint32_t b) {
    return ctx_ptr ? box_js_val((JSContext *)ctx_ptr, JS_NewBool((JSContext *)ctx_ptr, b != 0)) : NULL;
}

void *vael_qjs_val_f64(void *ctx_ptr, double n) {
    return ctx_ptr ? box_js_val((JSContext *)ctx_ptr, JS_NewFloat64((JSContext *)ctx_ptr, n)) : NULL;
}

void *vael_qjs_val_str(void *ctx_ptr, const uint8_t *s, size_t len) {
    JSContext *ctx = (JSContext *)ctx_ptr;
    if (!ctx) return NULL;
    return box_js_val(ctx, JS_NewStringLen(ctx, (const char *)(s ? s : (const uint8_t *)""), len));
}

void *vael_qjs_val_object(void *ctx_ptr) {
    JSContext *ctx = (JSContext *)ctx_ptr;
    return ctx ? box_js_val(ctx, JS_NewObject(ctx)) : NULL;
}

void *vael_qjs_val_array(void *ctx_ptr) {
    JSContext *ctx = (JSContext *)ctx_ptr;
    return ctx ? box_js_val(ctx, JS_NewArray(ctx)) : NULL;
}

void *vael_qjs_val_uint8_array(void *ctx_ptr, const uint8_t *data, size_t len) {
    JSContext *ctx = (JSContext *)ctx_ptr;
    if (!ctx) return NULL;
    JSValue arr = JS_NewUint8ArrayCopy(ctx, data ? data : (const uint8_t *)"", len);
    if (JS_IsException(arr)) return NULL;
    return box_js_val(ctx, arr);
}

void *vael_qjs_global_object(void *ctx_ptr) {
    JSContext *ctx = (JSContext *)ctx_ptr;
    return ctx ? box_js_val(ctx, JS_GetGlobalObject(ctx)) : NULL;
}

void *vael_qjs_eval_value(void *ctx_ptr,
                          const uint8_t *code, size_t code_len,
                          const uint8_t *filename, size_t filename_len,
                          uint8_t *err_buf, size_t err_cap, size_t *err_len) {
    JSContext *ctx = (JSContext *)ctx_ptr;
    if (!ctx) return NULL;
    char *code_c = dup_cstr(code, code_len);
    char *file_c = dup_cstr(filename && filename_len > 0 ? filename : (const uint8_t *)"<eval>",
                            filename && filename_len > 0 ? filename_len : 6);
    if (!code_c || !file_c) {
        free(code_c);
        free(file_c);
        write_err_cstr("out of memory", err_buf, err_cap, err_len);
        return NULL;
    }
    JSValue v = JS_Eval(ctx, code_c, code_len, file_c, JS_EVAL_TYPE_GLOBAL);
    free(code_c);
    free(file_c);
    if (JS_IsException(v)) {
        format_pending_exception(ctx, err_buf, err_cap, err_len);
        return NULL;
    }
    if (drain_jobs(JS_GetRuntime(ctx), err_buf, err_cap, err_len) != VAEL_QJS_OK) {
        JS_FreeValue(ctx, v);
        return NULL;
    }
    return box_js_val(ctx, v);
}

uint32_t vael_qjs_val_kind(void *val_ptr) {
    VaelQjsVal *box = (VaelQjsVal *)val_ptr;
    if (!box) return VAEL_QJS_KIND_UNDEFINED;
    return value_kind(box->ctx, box->val);
}

int32_t vael_qjs_val_as_bool(void *val_ptr, uint32_t *out) {
    VaelQjsVal *box = (VaelQjsVal *)val_ptr;
    if (!box || !out) return VAEL_QJS_ERR_INVALID;
    int b = JS_ToBool(box->ctx, box->val);
    if (b < 0) return VAEL_QJS_ERR_EXCEPTION;
    *out = b ? 1u : 0u;
    return VAEL_QJS_OK;
}

int32_t vael_qjs_val_as_f64(void *val_ptr, double *out) {
    VaelQjsVal *box = (VaelQjsVal *)val_ptr;
    if (!box || !out) return VAEL_QJS_ERR_INVALID;
    if (JS_ToFloat64(box->ctx, out, box->val) < 0) {
        return VAEL_QJS_ERR_EXCEPTION;
    }
    return VAEL_QJS_OK;
}

int32_t vael_qjs_val_as_str(void *val_ptr,
                            uint8_t *out_buf, size_t out_cap, size_t *out_len) {
    VaelQjsVal *box = (VaelQjsVal *)val_ptr;
    if (!box) return VAEL_QJS_ERR_INVALID;
    size_t slen = 0;
    const char *s = JS_ToCStringLen(box->ctx, &slen, box->val);
    if (!s) return VAEL_QJS_ERR_EXCEPTION;
    int rc = write_bytes(s, slen, out_buf, out_cap, out_len);
    JS_FreeCString(box->ctx, s);
    return rc;
}

int32_t vael_qjs_val_bytes_ptr(void *val_ptr, uint64_t *out_ptr, size_t *out_len) {
    VaelQjsVal *box = (VaelQjsVal *)val_ptr;
    if (!box || !out_ptr || !out_len) return VAEL_QJS_ERR_INVALID;
    size_t byte_offset = 0, byte_len = 0, bytes_per_elem = 0;
    JSValue ab = JS_GetTypedArrayBuffer(box->ctx, box->val, &byte_offset, &byte_len, &bytes_per_elem);
    if (!JS_IsException(ab)) {
        size_t ab_size = 0;
        uint8_t *ptr = JS_GetArrayBuffer(box->ctx, &ab_size, ab);
        JS_FreeValue(box->ctx, ab);
        if (!ptr) {
            /* JS_GetArrayBuffer throws (TypeError on a detached buffer)
               and returns NULL with the exception still pending on the
               context: clear it so it cannot leak into the next JS call.
               A genuinely empty buffer may also yield NULL with no
               exception pending; that stays a valid zero-length view. */
            if (JS_HasException(box->ctx)) {
                JS_FreeValue(box->ctx, JS_GetException(box->ctx));
                return VAEL_QJS_ERR_INVALID;
            }
            if (byte_len > 0) return VAEL_QJS_ERR_INVALID;
        }
        *out_ptr = (ptr && byte_len > 0) ? (uint64_t)(uintptr_t)(ptr + byte_offset) : 0;
        *out_len = byte_len;
        return VAEL_QJS_OK;
    }
    JS_FreeValue(box->ctx, JS_GetException(box->ctx));
    size_t ab_size = 0;
    uint8_t *ptr = JS_GetArrayBuffer(box->ctx, &ab_size, box->val);
    if (!ptr) {
        /* Same detached/invalid-class failure as above: JS_GetArrayBuffer
           leaves a pending TypeError that must be cleared here. */
        if (JS_HasException(box->ctx)) JS_FreeValue(box->ctx, JS_GetException(box->ctx));
        return VAEL_QJS_ERR_INVALID;
    }
    *out_ptr = ab_size > 0 ? (uint64_t)(uintptr_t)ptr : 0;
    *out_len = ab_size;
    return VAEL_QJS_OK;
}

int32_t vael_qjs_val_as_bytes(void *val_ptr,
                              uint8_t *out_buf, size_t out_cap, size_t *out_len) {
    VaelQjsVal *box = (VaelQjsVal *)val_ptr;
    if (!box) return VAEL_QJS_ERR_INVALID;
    size_t byte_offset = 0, byte_len = 0, bytes_per_elem = 0;
    JSValue ab = JS_GetTypedArrayBuffer(box->ctx, box->val, &byte_offset, &byte_len, &bytes_per_elem);
    if (!JS_IsException(ab)) {
        size_t ab_size = 0;
        uint8_t *ptr = JS_GetArrayBuffer(box->ctx, &ab_size, ab);
        JS_FreeValue(box->ctx, ab);
        if (!ptr) {
            if (JS_HasException(box->ctx)) JS_FreeValue(box->ctx, JS_GetException(box->ctx));
            return VAEL_QJS_ERR_INVALID;
        }
        return write_bytes((const char *)(ptr + byte_offset), byte_len, out_buf, out_cap, out_len);
    }
    JS_FreeValue(box->ctx, JS_GetException(box->ctx));
    size_t ab_size = 0;
    uint8_t *ptr = JS_GetArrayBuffer(box->ctx, &ab_size, box->val);
    if (!ptr) {
        if (JS_HasException(box->ctx)) JS_FreeValue(box->ctx, JS_GetException(box->ctx));
        return VAEL_QJS_ERR_INVALID;
    }
    return write_bytes((const char *)ptr, ab_size, out_buf, out_cap, out_len);
}

void *vael_qjs_val_get_prop(void *obj_ptr, const uint8_t *key, size_t key_len,
                            uint8_t *err_buf, size_t err_cap, size_t *err_len) {
    VaelQjsVal *box = (VaelQjsVal *)obj_ptr;
    if (!box || !key || key_len == 0) return NULL;
    char *k = dup_cstr(key, key_len);
    if (!k) return NULL;
    JSValue v = JS_GetPropertyStr(box->ctx, box->val, k);
    free(k);
    if (JS_IsException(v)) {
        format_pending_exception(box->ctx, err_buf, err_cap, err_len);
        return NULL;
    }
    return box_js_val(box->ctx, v);
}

int32_t vael_qjs_val_set_prop(void *obj_ptr, const uint8_t *key, size_t key_len,
                              void *val_ptr,
                              uint8_t *err_buf, size_t err_cap, size_t *err_len) {
    VaelQjsVal *obj = (VaelQjsVal *)obj_ptr;
    VaelQjsVal *val = (VaelQjsVal *)val_ptr;
    if (!obj || !val || !key || key_len == 0) return VAEL_QJS_ERR_INVALID;
    char *k = dup_cstr(key, key_len);
    if (!k) return VAEL_QJS_ERR_NOMEM;
    int r = JS_SetPropertyStr(obj->ctx, obj->val, k, JS_DupValue(obj->ctx, val->val));
    free(k);
    if (r < 0) {
        format_pending_exception(obj->ctx, err_buf, err_cap, err_len);
        return VAEL_QJS_ERR_EXCEPTION;
    }
    return VAEL_QJS_OK;
}

int32_t vael_qjs_val_array_len(void *arr_ptr, uint64_t *out_len) {
    VaelQjsVal *arr = (VaelQjsVal *)arr_ptr;
    if (!arr || !out_len) return VAEL_QJS_ERR_INVALID;
    int64_t len = 0;
    if (JS_GetLength(arr->ctx, arr->val, &len) < 0) {
        return VAEL_QJS_ERR_EXCEPTION;
    }
    *out_len = len > 0 ? (uint64_t)len : 0;
    return VAEL_QJS_OK;
}

void *vael_qjs_val_get_index(void *arr_ptr, uint32_t idx,
                             uint8_t *err_buf, size_t err_cap, size_t *err_len) {
    VaelQjsVal *arr = (VaelQjsVal *)arr_ptr;
    if (!arr) return NULL;
    JSValue v = JS_GetPropertyUint32(arr->ctx, arr->val, idx);
    if (JS_IsException(v)) {
        format_pending_exception(arr->ctx, err_buf, err_cap, err_len);
        return NULL;
    }
    return box_js_val(arr->ctx, v);
}

int32_t vael_qjs_val_set_index(void *arr_ptr, uint32_t idx, void *val_ptr,
                               uint8_t *err_buf, size_t err_cap, size_t *err_len) {
    VaelQjsVal *arr = (VaelQjsVal *)arr_ptr;
    VaelQjsVal *val = (VaelQjsVal *)val_ptr;
    if (!arr || !val) return VAEL_QJS_ERR_INVALID;
    int r = JS_SetPropertyUint32(arr->ctx, arr->val, idx, JS_DupValue(arr->ctx, val->val));
    if (r < 0) {
        format_pending_exception(arr->ctx, err_buf, err_cap, err_len);
        return VAEL_QJS_ERR_EXCEPTION;
    }
    return VAEL_QJS_OK;
}

void *vael_qjs_val_call(void *fn_ptr, void *this_ptr,
                        void *const *arg_ptrs, size_t argc,
                        uint8_t *err_buf, size_t err_cap, size_t *err_len) {
    VaelQjsVal *fn = (VaelQjsVal *)fn_ptr;
    if (!fn) return NULL;
    JSValue this_val = this_ptr ? ((VaelQjsVal *)this_ptr)->val : JS_UNDEFINED;
    JSValue *args = NULL;
    if (argc > 0) {
        args = (JSValue *)malloc(argc * sizeof(JSValue));
        if (!args) {
            write_err_cstr("out of memory", err_buf, err_cap, err_len);
            return NULL;
        }
        for (size_t i = 0; i < argc; i++) {
            args[i] = arg_ptrs[i] ? ((VaelQjsVal *)arg_ptrs[i])->val : JS_UNDEFINED;
        }
    }
    JSValue res = JS_Call(fn->ctx, fn->val, this_val, (int)argc, args);
    free(args);
    if (JS_IsException(res)) {
        format_pending_exception(fn->ctx, err_buf, err_cap, err_len);
        return NULL;
    }
    return box_js_val(fn->ctx, res);
}

static JSValue vael_qjs_host_trampoline(JSContext *ctx, JSValueConst this_val,
                                        int argc, JSValueConst *argv,
                                        int magic, JSValue *func_data) {
    (void)this_val;
    (void)magic;
    int64_t cb_id_i = 0;
    int64_t fn_addr_i = 0;
    JS_ToBigInt64(ctx, &cb_id_i, func_data[0]);
    JS_ToBigInt64(ctx, &fn_addr_i, func_data[1]);
    VaelQjsHostCallback cb = (VaelQjsHostCallback)(uintptr_t)(uint64_t)fn_addr_i;
    if (!cb) return JS_UNDEFINED;

    VaelQjsCallInfo info;
    memset(&info, 0, sizeof(info));
    info.ctx = ctx;
    info.argc = argc;
    info.argv = argv;

    int32_t rc = cb((uint64_t)cb_id_i, &info);
    if (rc != VAEL_QJS_OK || info.has_err) {
        if (info.has_ret) JS_FreeValue(ctx, info.ret_val);
        const char *msg = info.err_msg[0] ? info.err_msg : "host callback failed";
        JSValue err = JS_NewError(ctx);
        JS_SetPropertyStr(ctx, err, "message", JS_NewString(ctx, msg));
        return JS_Throw(ctx, err);
    }
    return info.has_ret ? info.ret_val : JS_UNDEFINED;
}

int32_t vael_qjs_register_host_fn(void *ctx_ptr,
                                  const uint8_t *name, size_t name_len,
                                  uint64_t callback_id,
                                  VaelQjsHostCallback cb,
                                  uint8_t *err_buf, size_t err_cap, size_t *err_len) {
    JSContext *ctx = (JSContext *)ctx_ptr;
    if (!ctx || !name || name_len == 0 || !cb) return VAEL_QJS_ERR_INVALID;
    char *name_c = dup_cstr(name, name_len);
    if (!name_c) return VAEL_QJS_ERR_NOMEM;

    JSValue data[2];
    data[0] = JS_NewBigInt64(ctx, (int64_t)callback_id);
    data[1] = JS_NewBigInt64(ctx, (int64_t)(uintptr_t)cb);
    JSValue fn = JS_NewCFunctionData(ctx, vael_qjs_host_trampoline, 0, 0, 2, data);
    JS_FreeValue(ctx, data[0]);
    JS_FreeValue(ctx, data[1]);
    if (JS_IsException(fn)) {
        free(name_c);
        format_pending_exception(ctx, err_buf, err_cap, err_len);
        return VAEL_QJS_ERR_EXCEPTION;
    }

    JSValue global = JS_GetGlobalObject(ctx);
    int r = JS_SetPropertyStr(ctx, global, name_c, fn);
    JS_FreeValue(ctx, global);
    free(name_c);
    if (r < 0) {
        format_pending_exception(ctx, err_buf, err_cap, err_len);
        return VAEL_QJS_ERR_EXCEPTION;
    }
    return VAEL_QJS_OK;
}

typedef struct VaelQjsPromiseResolver {
    JSContext *ctx;
    JSValue promise;
    JSValue resolve_fn;
    JSValue reject_fn;
} VaelQjsPromiseResolver;

void *vael_qjs_promise_resolver_new(void *ctx_ptr) {
    JSContext *ctx = (JSContext *)ctx_ptr;
    if (!ctx) return NULL;
    JSValue funcs[2] = { JS_UNDEFINED, JS_UNDEFINED };
    JSValue promise = JS_NewPromiseCapability(ctx, funcs);
    if (JS_IsException(promise)) return NULL;
    VaelQjsPromiseResolver *pr = (VaelQjsPromiseResolver *)malloc(sizeof(VaelQjsPromiseResolver));
    if (!pr) {
        JS_FreeValue(ctx, promise);
        JS_FreeValue(ctx, funcs[0]);
        JS_FreeValue(ctx, funcs[1]);
        return NULL;
    }
    pr->ctx = ctx;
    pr->promise = promise;
    pr->resolve_fn = funcs[0];
    pr->reject_fn = funcs[1];
    return pr;
}

void *vael_qjs_promise_resolver_promise(void *pr_ptr) {
    VaelQjsPromiseResolver *pr = (VaelQjsPromiseResolver *)pr_ptr;
    if (!pr) return NULL;
    return box_js_val(pr->ctx, JS_DupValue(pr->ctx, pr->promise));
}

int32_t vael_qjs_promise_resolver_resolve(void *pr_ptr, void *val_ptr) {
    VaelQjsPromiseResolver *pr = (VaelQjsPromiseResolver *)pr_ptr;
    VaelQjsVal *v = (VaelQjsVal *)val_ptr;
    if (!pr || !v) return VAEL_QJS_ERR_INVALID;
    JSValue args[1] = { v->val };
    JSValue r = JS_Call(pr->ctx, pr->resolve_fn, JS_UNDEFINED, 1, args);
    if (JS_IsException(r)) {
        JS_FreeValue(pr->ctx, JS_GetException(pr->ctx));
        return VAEL_QJS_ERR_EXCEPTION;
    }
    JS_FreeValue(pr->ctx, r);
    return VAEL_QJS_OK;
}

int32_t vael_qjs_promise_resolver_reject(void *pr_ptr, void *val_ptr) {
    VaelQjsPromiseResolver *pr = (VaelQjsPromiseResolver *)pr_ptr;
    VaelQjsVal *v = (VaelQjsVal *)val_ptr;
    if (!pr || !v) return VAEL_QJS_ERR_INVALID;
    JSValue args[1] = { v->val };
    JSValue r = JS_Call(pr->ctx, pr->reject_fn, JS_UNDEFINED, 1, args);
    if (JS_IsException(r)) {
        JS_FreeValue(pr->ctx, JS_GetException(pr->ctx));
        return VAEL_QJS_ERR_EXCEPTION;
    }
    JS_FreeValue(pr->ctx, r);
    return VAEL_QJS_OK;
}

void vael_qjs_promise_resolver_free(void *pr_ptr) {
    VaelQjsPromiseResolver *pr = (VaelQjsPromiseResolver *)pr_ptr;
    if (!pr) return;
    JS_FreeValue(pr->ctx, pr->promise);
    JS_FreeValue(pr->ctx, pr->resolve_fn);
    JS_FreeValue(pr->ctx, pr->reject_fn);
    free(pr);
}
