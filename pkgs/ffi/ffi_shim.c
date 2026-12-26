/* Cross-platform zero-dependency dynamic FFI shim for vaeljs.ffi (dlopen/LoadLibrary). */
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

static int is_valid_type(uint8_t tag) {
    return tag <= TY_STR;
}

static int is_float_type(uint8_t tag) {
    return tag == TY_F32 || tag == TY_F64;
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
    if (argc > 8 || argc > VAEL_FFI_MAX_ARGS) {
        write_err("FFI call exceeds supported argument count (max 8)", err_buf, err_cap, err_len);
        return -1;
    }
    if (!is_valid_type(ret_tag)) {
        write_err("unsupported return type", err_buf, err_cap, err_len);
        return -1;
    }

    uintptr_t a[8] = {0, 0, 0, 0, 0, 0, 0, 0};
    double fa[8] = {0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0};
    char *owned_strs[8] = {NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL};
    int all_float = (argc > 0);
    int any_float = 0;

    for (uint32_t i = 0; i < argc; i++) {
        uint8_t tag = arg_tags[i];
        if (tag == TY_VOID) {
            write_err("void is not valid in argument position", err_buf, err_cap, err_len);
            goto cleanup_err;
        }
        if (!is_valid_type(tag)) {
            write_err("unsupported argument type", err_buf, err_cap, err_len);
            goto cleanup_err;
        }
        if (is_float_type(tag)) {
            any_float = 1;
            fa[i] = arg_f64s[i];
        } else {
            all_float = 0;
            if (tag == TY_STR) {
                uint64_t off = str_offsets[i];
                uint64_t slen = str_lens[i];
                char *s = (char *)malloc((size_t)slen + 1);
                if (!s) {
                    write_err("out of memory", err_buf, err_cap, err_len);
                    goto cleanup_err;
                }
                if (slen > 0 && str_blob) memcpy(s, str_blob + off, (size_t)slen);
                s[slen] = '\0';
                owned_strs[i] = s;
                a[i] = (uintptr_t)s;
            } else {
                a[i] = (uintptr_t)arg_bits[i];
            }
        }
    }

    if (out_bits) *out_bits = 0;
    if (out_f64) *out_f64 = 0.0;

    if (any_float && !all_float) {
        write_err("mixed float and integer FFI signatures are not supported in zero-dep mode", err_buf, err_cap, err_len);
        goto cleanup_err;
    }

    if (is_float_type(ret_tag)) {
        double r = 0.0;
        if (all_float) {
            if (argc == 1) r = ((double (*)(double))(uintptr_t)sym_addr)(fa[0]);
            else if (argc == 2) r = ((double (*)(double, double))(uintptr_t)sym_addr)(fa[0], fa[1]);
            else if (argc == 3) r = ((double (*)(double, double, double))(uintptr_t)sym_addr)(fa[0], fa[1], fa[2]);
            else {
                write_err("unsupported float argument arity", err_buf, err_cap, err_len);
                goto cleanup_err;
            }
        } else {
            if (argc == 0) r = ((double (*)(void))(uintptr_t)sym_addr)();
            else if (argc == 1) r = ((double (*)(uintptr_t))(uintptr_t)sym_addr)(a[0]);
            else if (argc == 2) r = ((double (*)(uintptr_t, uintptr_t))(uintptr_t)sym_addr)(a[0], a[1]);
            else {
                write_err("unsupported integer-to-float argument arity", err_buf, err_cap, err_len);
                goto cleanup_err;
            }
        }
        if (out_f64) *out_f64 = r;
    } else {
        uint64_t r = 0;
        switch (argc) {
            case 0: r = ((uint64_t (*)(void))(uintptr_t)sym_addr)(); break;
            case 1: r = ((uint64_t (*)(uintptr_t))(uintptr_t)sym_addr)(a[0]); break;
            case 2: r = ((uint64_t (*)(uintptr_t, uintptr_t))(uintptr_t)sym_addr)(a[0], a[1]); break;
            case 3: r = ((uint64_t (*)(uintptr_t, uintptr_t, uintptr_t))(uintptr_t)sym_addr)(a[0], a[1], a[2]); break;
            case 4: r = ((uint64_t (*)(uintptr_t, uintptr_t, uintptr_t, uintptr_t))(uintptr_t)sym_addr)(a[0], a[1], a[2], a[3]); break;
            case 5: r = ((uint64_t (*)(uintptr_t, uintptr_t, uintptr_t, uintptr_t, uintptr_t))(uintptr_t)sym_addr)(a[0], a[1], a[2], a[3], a[4]); break;
            case 6: r = ((uint64_t (*)(uintptr_t, uintptr_t, uintptr_t, uintptr_t, uintptr_t, uintptr_t))(uintptr_t)sym_addr)(a[0], a[1], a[2], a[3], a[4], a[5]); break;
            case 7: r = ((uint64_t (*)(uintptr_t, uintptr_t, uintptr_t, uintptr_t, uintptr_t, uintptr_t, uintptr_t))(uintptr_t)sym_addr)(a[0], a[1], a[2], a[3], a[4], a[5], a[6]); break;
            case 8: r = ((uint64_t (*)(uintptr_t, uintptr_t, uintptr_t, uintptr_t, uintptr_t, uintptr_t, uintptr_t, uintptr_t))(uintptr_t)sym_addr)(a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7]); break;
            default: break;
        }
        switch (ret_tag) {
            case TY_VOID: break;
            case TY_BOOL: if (out_bits) *out_bits = (r & 0xff) ? 1 : 0; break;
            case TY_CHAR:
            case TY_I8:   if (out_bits) *out_bits = (uint64_t)(int64_t)(int8_t)(r & 0xff); break;
            case TY_U8:   if (out_bits) *out_bits = (uint64_t)(uint8_t)(r & 0xff); break;
            case TY_I16:  if (out_bits) *out_bits = (uint64_t)(int64_t)(int16_t)(r & 0xffff); break;
            case TY_U16:  if (out_bits) *out_bits = (uint64_t)(uint16_t)(r & 0xffff); break;
            case TY_I32:  if (out_bits) *out_bits = (uint64_t)(int64_t)(int32_t)(r & 0xffffffffu); break;
            case TY_U32:  if (out_bits) *out_bits = (uint64_t)(uint32_t)(r & 0xffffffffu); break;
            default:      if (out_bits) *out_bits = r; break;
        }
    }

    for (uint32_t i = 0; i < 8; i++) free(owned_strs[i]);
    return 0;

cleanup_err:
    for (uint32_t i = 0; i < 8; i++) free(owned_strs[i]);
    return -1;
}

static int vael_ffi_ptr_add(uint64_t ptr, uint64_t offset, uintptr_t *out) {
    if (ptr == 0 || !out) return -1;
    uintptr_t base = (uintptr_t)ptr;
    if ((uint64_t)base != ptr) return -1;
    if (offset > (uint64_t)UINTPTR_MAX - (uint64_t)base) return -1;
    *out = (uintptr_t)((uint64_t)base + offset);
    return 0;
}

static int vael_ffi_range_ok(uintptr_t addr, size_t len) {
    if (len == 0) return 1;
    return (len - 1) <= (size_t)(UINTPTR_MAX - addr);
}

int32_t vael_ffi_read_cstring(
    uint64_t ptr,
    uint8_t *out_buf,
    size_t max_len,
    size_t *out_len
) {
    uintptr_t addr = 0;
    if (vael_ffi_ptr_add(ptr, 0, &addr) != 0) return -1;
    if (!vael_ffi_range_ok(addr, max_len)) return -1;
    const char *s = (const char *)addr;
    size_t n = 0;
    while (n < max_len && s[n] != '\0') n++;
    if (out_buf && n > 0) memcpy(out_buf, s, n);
    if (out_len) *out_len = n;
    return 0;
}

#define VAEL_FFI_DEFINE_READ(NAME, CTYPE) \
int32_t NAME(uint64_t ptr, uint64_t offset, CTYPE *out) { \
    uintptr_t addr = 0; \
    if (!out || vael_ffi_ptr_add(ptr, offset, &addr) != 0) return -1; \
    if (!vael_ffi_range_ok(addr, sizeof(CTYPE))) return -1; \
    CTYPE val; \
    memcpy(&val, (const void *)addr, sizeof(val)); \
    *out = val; \
    return 0; \
}

#define VAEL_FFI_DEFINE_WRITE(NAME, CTYPE) \
int32_t NAME(uint64_t ptr, uint64_t offset, CTYPE value) { \
    uintptr_t addr = 0; \
    if (vael_ffi_ptr_add(ptr, offset, &addr) != 0) return -1; \
    if (!vael_ffi_range_ok(addr, sizeof(CTYPE))) return -1; \
    memcpy((void *)addr, &value, sizeof(value)); \
    return 0; \
}

VAEL_FFI_DEFINE_READ(vael_ffi_read_i8, int8_t)
VAEL_FFI_DEFINE_READ(vael_ffi_read_u8, uint8_t)
VAEL_FFI_DEFINE_READ(vael_ffi_read_i16, int16_t)
VAEL_FFI_DEFINE_READ(vael_ffi_read_u16, uint16_t)
VAEL_FFI_DEFINE_READ(vael_ffi_read_i32, int32_t)
VAEL_FFI_DEFINE_READ(vael_ffi_read_u32, uint32_t)
VAEL_FFI_DEFINE_READ(vael_ffi_read_i64, int64_t)
VAEL_FFI_DEFINE_READ(vael_ffi_read_u64, uint64_t)
VAEL_FFI_DEFINE_READ(vael_ffi_read_f32, float)
VAEL_FFI_DEFINE_READ(vael_ffi_read_f64, double)

int32_t vael_ffi_read_ptr(uint64_t ptr, uint64_t offset, uint64_t *out) {
    uintptr_t addr = 0;
    if (!out || vael_ffi_ptr_add(ptr, offset, &addr) != 0) return -1;
    if (!vael_ffi_range_ok(addr, sizeof(uintptr_t))) return -1;
    uintptr_t val = 0;
    memcpy(&val, (const void *)addr, sizeof(val));
    *out = (uint64_t)val;
    return 0;
}

VAEL_FFI_DEFINE_WRITE(vael_ffi_write_i8, int8_t)
VAEL_FFI_DEFINE_WRITE(vael_ffi_write_u8, uint8_t)
VAEL_FFI_DEFINE_WRITE(vael_ffi_write_i16, int16_t)
VAEL_FFI_DEFINE_WRITE(vael_ffi_write_u16, uint16_t)
VAEL_FFI_DEFINE_WRITE(vael_ffi_write_i32, int32_t)
VAEL_FFI_DEFINE_WRITE(vael_ffi_write_u32, uint32_t)
VAEL_FFI_DEFINE_WRITE(vael_ffi_write_i64, int64_t)
VAEL_FFI_DEFINE_WRITE(vael_ffi_write_u64, uint64_t)
VAEL_FFI_DEFINE_WRITE(vael_ffi_write_f32, float)
VAEL_FFI_DEFINE_WRITE(vael_ffi_write_f64, double)

int32_t vael_ffi_write_ptr(uint64_t ptr, uint64_t offset, uint64_t value) {
    uintptr_t addr = 0;
    if (vael_ffi_ptr_add(ptr, offset, &addr) != 0) return -1;
    if (!vael_ffi_range_ok(addr, sizeof(uintptr_t))) return -1;
    uintptr_t val = (uintptr_t)value;
    memcpy((void *)addr, &val, sizeof(val));
    return 0;
}

int32_t vael_ffi_read_bytes(
    uint64_t ptr,
    uint64_t offset,
    uint8_t *out_buf,
    size_t len
) {
    uintptr_t addr = 0;
    if (vael_ffi_ptr_add(ptr, offset, &addr) != 0) return -1;
    if (len == 0) return 0;
    if (!out_buf) return -1;
    if (!vael_ffi_range_ok(addr, len)) return -1;
    memcpy(out_buf, (const void *)addr, len);
    return 0;
}

int32_t vael_ffi_write_bytes(
    uint64_t ptr,
    uint64_t offset,
    const uint8_t *src,
    size_t len
) {
    uintptr_t addr = 0;
    if (vael_ffi_ptr_add(ptr, offset, &addr) != 0) return -1;
    if (len == 0) return 0;
    if (!src) return -1;
    if (!vael_ffi_range_ok(addr, len)) return -1;
    memcpy((void *)addr, src, len);
    return 0;
}

int32_t vael_ffi_write_cstring(
    uint64_t ptr,
    uint64_t offset,
    const uint8_t *src,
    size_t src_len,
    size_t max_len
) {
    uintptr_t addr = 0;
    if (vael_ffi_ptr_add(ptr, offset, &addr) != 0) return -1;
    if (max_len == 0 || src_len > max_len - 1) return -2;
    if (src_len > 0 && !src) return -1;
    if (!vael_ffi_range_ok(addr, src_len + 1)) return -1;
    uint8_t *dst = (uint8_t *)addr;
    if (src_len > 0) memcpy(dst, src, src_len);
    dst[src_len] = 0;
    return 0;
}

int32_t vael_ffi_copy_memory(uint64_t dst, uint64_t src, size_t len) {
    uintptr_t d = 0;
    uintptr_t s = 0;
    if (vael_ffi_ptr_add(dst, 0, &d) != 0) return -1;
    if (vael_ffi_ptr_add(src, 0, &s) != 0) return -1;
    if (len == 0) return 0;
    if (!vael_ffi_range_ok(d, len)) return -1;
    if (!vael_ffi_range_ok(s, len)) return -1;
    memmove((void *)d, (const void *)s, len);
    return 0;
}

int32_t vael_ffi_alloc(size_t len, uint64_t *out_ptr) {
    if (len == 0 || !out_ptr) return -1;
    void *p = calloc(1, len);
    if (!p) return -1;
    *out_ptr = (uint64_t)(uintptr_t)p;
    return 0;
}

void vael_ffi_free(uint64_t ptr) {
    if (ptr != 0) {
        free((void *)(uintptr_t)ptr);
    }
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
