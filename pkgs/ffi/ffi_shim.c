/* Cross-platform dynamic FFI shim for vaeljs.ffi (dlopen/LoadLibrary + libffi). */
#include <ffi.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <stdio.h>

#ifdef _WIN32
#include <windows.h>
#else
#include <dlfcn.h>
#endif

#define VAEL_FFI_MAX_ARGS 64

/* Type tags matching vaeljs.ffi.FfiType */
enum {
    TY_VOID = 0,
    TY_BOOL = 1,
    TY_CHAR = 2,
    TY_I8 = 3,
    TY_U8 = 4,
    TY_I16 = 5,
    TY_U16 = 6,
    TY_I32 = 7,
    TY_U32 = 8,
    TY_I64 = 9,
    TY_U64 = 10,
    TY_F32 = 11,
    TY_F64 = 12,
    TY_PTR = 13,
    TY_STR = 14
};

static void write_err(const char *msg, uint8_t *buf, size_t cap, size_t *out_len) {
    if (!msg) msg = "unknown FFI error";
    size_t n = strlen(msg);
    if (cap > 0 && buf) {
        size_t copy = n < cap ? n : cap;
        memcpy(buf, msg, copy);
        if (out_len) *out_len = copy;
    } else if (out_len) {
        *out_len = 0;
    }
}

static ffi_type *to_libffi_type(uint8_t tag) {
    switch (tag) {
        case TY_VOID: return &ffi_type_void;
        case TY_BOOL: return &ffi_type_uint8;
        case TY_CHAR: return &ffi_type_schar;
        case TY_I8:   return &ffi_type_sint8;
        case TY_U8:   return &ffi_type_uint8;
        case TY_I16:  return &ffi_type_sint16;
        case TY_U16:  return &ffi_type_uint16;
        case TY_I32:  return &ffi_type_sint32;
        case TY_U32:  return &ffi_type_uint32;
        case TY_I64:  return &ffi_type_sint64;
        case TY_U64:  return &ffi_type_uint64;
        case TY_F32:  return &ffi_type_float;
        case TY_F64:  return &ffi_type_double;
        case TY_PTR:  return &ffi_type_pointer;
        case TY_STR:  return &ffi_type_pointer;
        default:      return NULL;
    }
}

int32_t vael_ffi_open(
    const uint8_t *path,
    size_t path_len,
    uint64_t *out_handle,
    uint8_t *err_buf,
    size_t err_cap,
    size_t *err_len
) {
    if (!out_handle) {
        write_err("out_handle is null", err_buf, err_cap, err_len);
        return -1;
    }
    char *cpath = NULL;
    if (path && path_len > 0) {
        cpath = (char *)malloc(path_len + 1);
        if (!cpath) {
            write_err("out of memory", err_buf, err_cap, err_len);
            return -1;
        }
        memcpy(cpath, path, path_len);
        cpath[path_len] = '\0';
    }
#ifdef _WIN32
    HMODULE h = cpath ? LoadLibraryA(cpath) : GetModuleHandleA(NULL);
    free(cpath);
    if (!h) {
        write_err("LoadLibraryA failed", err_buf, err_cap, err_len);
        return -1;
    }
    *out_handle = (uint64_t)(uintptr_t)h;
#else
    void *h = dlopen(cpath, RTLD_NOW | RTLD_LOCAL);
    free(cpath);
    if (!h) {
        write_err(dlerror(), err_buf, err_cap, err_len);
        return -1;
    }
    *out_handle = (uint64_t)(uintptr_t)h;
#endif
    return 0;
}

int32_t vael_ffi_close(uint64_t handle, uint8_t is_self) {
    if (handle == 0) return -1;
    if (is_self) return 0;
#ifdef _WIN32
    return FreeLibrary((HMODULE)(uintptr_t)handle) ? 0 : -1;
#else
    return dlclose((void *)(uintptr_t)handle) == 0 ? 0 : -1;
#endif
}

int32_t vael_ffi_symbol(
    uint64_t handle,
    const uint8_t *name,
    size_t name_len,
    uint64_t *out_addr,
    uint8_t *err_buf,
    size_t err_cap,
    size_t *err_len
) {
    if (!handle || !name || name_len == 0 || !out_addr) {
        write_err("invalid symbol lookup arguments", err_buf, err_cap, err_len);
        return -1;
    }
    char *cname = (char *)malloc(name_len + 1);
    if (!cname) {
        write_err("out of memory", err_buf, err_cap, err_len);
        return -1;
    }
    memcpy(cname, name, name_len);
    cname[name_len] = '\0';
#ifdef _WIN32
    FARPROC sym = GetProcAddress((HMODULE)(uintptr_t)handle, cname);
    free(cname);
    if (!sym) {
        write_err("GetProcAddress failed", err_buf, err_cap, err_len);
        return -1;
    }
    *out_addr = (uint64_t)(uintptr_t)sym;
#else
    dlerror();
    void *sym = dlsym((void *)(uintptr_t)handle, cname);
    const char *err = dlerror();
    free(cname);
    if (err != NULL || sym == NULL) {
        write_err(err ? err : "symbol not found", err_buf, err_cap, err_len);
        return -1;
    }
    *out_addr = (uint64_t)(uintptr_t)sym;
#endif
    return 0;
}

int32_t vael_ffi_call(
    uint64_t sym_addr,
    uint8_t ret_tag,
    const uint8_t *arg_tags,
    size_t arg_tags_len,
    const uint64_t *arg_bits,
    size_t arg_bits_len,
    const double *arg_f64s,
    size_t arg_f64s_len,
    const uint8_t *str_blob,
    size_t str_blob_len,
    const uint64_t *str_offsets,
    size_t str_offsets_len,
    const uint64_t *str_lens,
    size_t str_lens_len,
    uint32_t argc,
    uint64_t *out_bits,
    double *out_f64,
    uint8_t *err_buf,
    size_t err_cap,
    size_t *err_len
) {
    (void)arg_tags_len;
    (void)arg_bits_len;
    (void)arg_f64s_len;
    (void)str_blob_len;
    (void)str_offsets_len;
    (void)str_lens_len;
    if (sym_addr == 0) {
        write_err("null symbol address", err_buf, err_cap, err_len);
        return -1;
    }
    if (argc > VAEL_FFI_MAX_ARGS) {
        write_err("too many FFI arguments", err_buf, err_cap, err_len);
        return -1;
    }

    ffi_type *rtype = to_libffi_type(ret_tag);
    if (!rtype) {
        write_err("unsupported return type", err_buf, err_cap, err_len);
        return -1;
    }

    ffi_type *atypes[VAEL_FFI_MAX_ARGS];
    void *avalues[VAEL_FFI_MAX_ARGS];

    /* Storage slots for each argument */
    uint8_t  v_u8[VAEL_FFI_MAX_ARGS];
    int8_t   v_i8[VAEL_FFI_MAX_ARGS];
    uint16_t v_u16[VAEL_FFI_MAX_ARGS];
    int16_t  v_i16[VAEL_FFI_MAX_ARGS];
    uint32_t v_u32[VAEL_FFI_MAX_ARGS];
    int32_t  v_i32[VAEL_FFI_MAX_ARGS];
    uint64_t v_u64[VAEL_FFI_MAX_ARGS];
    int64_t  v_i64[VAEL_FFI_MAX_ARGS];
    float    v_f32[VAEL_FFI_MAX_ARGS];
    double   v_f64[VAEL_FFI_MAX_ARGS];
    void    *v_ptr[VAEL_FFI_MAX_ARGS];
    char    *owned_strs[VAEL_FFI_MAX_ARGS];
    memset(owned_strs, 0, sizeof(owned_strs));

    for (uint32_t i = 0; i < argc; i++) {
        uint8_t tag = arg_tags[i];
        if (tag == TY_VOID) {
            write_err("void is not valid in argument position", err_buf, err_cap, err_len);
            goto cleanup_err;
        }
        atypes[i] = to_libffi_type(tag);
        if (!atypes[i]) {
            write_err("unsupported argument type", err_buf, err_cap, err_len);
            goto cleanup_err;
        }
        switch (tag) {
            case TY_BOOL: v_u8[i] = arg_bits[i] ? 1 : 0; avalues[i] = &v_u8[i]; break;
            case TY_CHAR:
            case TY_I8:   v_i8[i] = (int8_t)arg_bits[i]; avalues[i] = &v_i8[i]; break;
            case TY_U8:   v_u8[i] = (uint8_t)arg_bits[i]; avalues[i] = &v_u8[i]; break;
            case TY_I16:  v_i16[i] = (int16_t)arg_bits[i]; avalues[i] = &v_i16[i]; break;
            case TY_U16:  v_u16[i] = (uint16_t)arg_bits[i]; avalues[i] = &v_u16[i]; break;
            case TY_I32:  v_i32[i] = (int32_t)arg_bits[i]; avalues[i] = &v_i32[i]; break;
            case TY_U32:  v_u32[i] = (uint32_t)arg_bits[i]; avalues[i] = &v_u32[i]; break;
            case TY_I64:  v_i64[i] = (int64_t)arg_bits[i]; avalues[i] = &v_i64[i]; break;
            case TY_U64:  v_u64[i] = arg_bits[i]; avalues[i] = &v_u64[i]; break;
            case TY_F32:  v_f32[i] = (float)arg_f64s[i]; avalues[i] = &v_f32[i]; break;
            case TY_F64:  v_f64[i] = arg_f64s[i]; avalues[i] = &v_f64[i]; break;
            case TY_PTR:  v_ptr[i] = (void *)(uintptr_t)arg_bits[i]; avalues[i] = &v_ptr[i]; break;
            case TY_STR: {
                uint64_t off = str_offsets[i];
                uint64_t slen = str_lens[i];
                char *s = (char *)malloc((size_t)slen + 1);
                if (!s) {
                    write_err("out of memory", err_buf, err_cap, err_len);
                    goto cleanup_err;
                }
                if (slen > 0 && str_blob) {
                    memcpy(s, str_blob + off, (size_t)slen);
                }
                s[slen] = '\0';
                owned_strs[i] = s;
                v_ptr[i] = s;
                avalues[i] = &v_ptr[i];
                break;
            }
            default:
                write_err("unsupported argument type", err_buf, err_cap, err_len);
                goto cleanup_err;
        }
    }

    ffi_cif cif;
    if (ffi_prep_cif(&cif, FFI_DEFAULT_ABI, argc, rtype, argc > 0 ? atypes : NULL) != FFI_OK) {
        write_err("ffi_prep_cif failed", err_buf, err_cap, err_len);
        goto cleanup_err;
    }

    if (out_bits) *out_bits = 0;
    if (out_f64) *out_f64 = 0.0;

    union {
        ffi_arg arg;
        ffi_sarg sarg;
        uint64_t u64;
        int64_t i64;
        float f32;
        double f64;
        void *ptr;
    } rval;
    memset(&rval, 0, sizeof(rval));

    void (*fn)(void) = (void (*)(void))(uintptr_t)sym_addr;
    ffi_call(&cif, fn, &rval, argc > 0 ? avalues : NULL);

    switch (ret_tag) {
        case TY_VOID: break;
        case TY_BOOL: if (out_bits) *out_bits = (uint8_t)rval.arg ? 1 : 0; break;
        case TY_CHAR:
        case TY_I8:   if (out_bits) *out_bits = (uint64_t)(int64_t)(int8_t)rval.sarg; break;
        case TY_U8:   if (out_bits) *out_bits = (uint64_t)(uint8_t)rval.arg; break;
        case TY_I16:  if (out_bits) *out_bits = (uint64_t)(int64_t)(int16_t)rval.sarg; break;
        case TY_U16:  if (out_bits) *out_bits = (uint64_t)(uint16_t)rval.arg; break;
        case TY_I32:  if (out_bits) *out_bits = (uint64_t)(int64_t)(int32_t)rval.sarg; break;
        case TY_U32:  if (out_bits) *out_bits = (uint64_t)(uint32_t)rval.arg; break;
        case TY_I64:  if (out_bits) *out_bits = (uint64_t)rval.i64; break;
        case TY_U64:  if (out_bits) *out_bits = rval.u64; break;
        case TY_F32:  if (out_f64) *out_f64 = (double)rval.f32; break;
        case TY_F64:  if (out_f64) *out_f64 = rval.f64; break;
        case TY_PTR:
        case TY_STR:  if (out_bits) *out_bits = (uint64_t)(uintptr_t)rval.ptr; break;
        default: break;
    }

    for (uint32_t i = 0; i < argc; i++) free(owned_strs[i]);
    return 0;

cleanup_err:
    for (uint32_t i = 0; i < argc; i++) free(owned_strs[i]);
    return -1;
}

int32_t vael_ffi_read_cstring(
    uint64_t ptr,
    uint8_t *out_buf,
    size_t max_len,
    size_t *out_len
) {
    if (ptr == 0) return -1;
    const char *s = (const char *)(uintptr_t)ptr;
    size_t n = 0;
    while (n < max_len && s[n] != '\0') n++;
    if (out_buf && n > 0) memcpy(out_buf, s, n);
    if (out_len) *out_len = n;
    return 0;
}

int32_t vael_ffi_platform_json(
    uint8_t *out_buf,
    size_t out_cap,
    size_t *out_len
) {
#if defined(_WIN32)
    const char *plat = "win32";
#elif defined(__APPLE__)
    const char *plat = "darwin";
#else
    const char *plat = "linux";
#endif
#if defined(__aarch64__) || defined(_M_ARM64)
    const char *arch = "arm64";
#else
    const char *arch = "x64";
#endif
    char tmp[64];
    int n = snprintf(tmp, sizeof(tmp), "{\"platform\":\"%s\",\"arch\":\"%s\"}", plat, arch);
    if (n < 0) return -1;
    size_t len = (size_t)n;
    if (out_buf && out_cap > 0) {
        size_t copy = len < out_cap ? len : out_cap;
        memcpy(out_buf, tmp, copy);
        if (out_len) *out_len = copy;
    } else if (out_len) {
        *out_len = 0;
    }
    return 0;
}
