/* Cross-platform zero-dependency dynamic FFI shim for vaeljs.ffi (dlopen/LoadLibrary). */
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <stdio.h>

#ifdef _WIN32
#include <windows.h>
#else
#include <dlfcn.h>
#include <pthread.h>
#endif

#define VAEL_FFI_MAX_ARGS 64
#define VAEL_FFI_MAX_CALLBACKS 64
#define VAEL_FFI_MAX_DISPATCH_DEPTH 16
#define VAEL_FFI_MAX_CACHED_LIBS 128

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

/* ============================================================================
 * Owner-scoped persistent shared-library handle cache
 *
 * Repeated FFI calls for the same (owner_id, path) reuse one dlopen'd handle
 * instead of dlclosing after every call, which would break libraries that
 * retain static state/callbacks across calls. The mutex is never held while
 * calling vael_ffi_open/vael_ffi_close so library constructors/destructors
 * cannot deadlock against the cache.
 * ========================================================================== */

typedef struct {
    uint8_t active;
    uint8_t is_self;
    uint32_t in_use;
    uint8_t pending_close;
    uint64_t owner_id;
    uint64_t handle;
    size_t path_len;
    char *path;
} vael_ffi_cached_lib_t;

static vael_ffi_cached_lib_t g_cached_libs[VAEL_FFI_MAX_CACHED_LIBS];

#ifdef _WIN32
static INIT_ONCE g_lib_lock_once = INIT_ONCE_STATIC_INIT;
static CRITICAL_SECTION g_lib_lock;

static BOOL CALLBACK vael_ffi_lib_init_lock(PINIT_ONCE once, PVOID param, PVOID *ctx) {
    (void)once;
    (void)param;
    (void)ctx;
    InitializeCriticalSection(&g_lib_lock);
    return TRUE;
}

static void vael_ffi_lib_lock(void) {
    InitOnceExecuteOnce(&g_lib_lock_once, vael_ffi_lib_init_lock, NULL, NULL);
    EnterCriticalSection(&g_lib_lock);
}

static void vael_ffi_lib_unlock(void) {
    LeaveCriticalSection(&g_lib_lock);
}
#else
static pthread_mutex_t g_lib_lock = PTHREAD_MUTEX_INITIALIZER;

static void vael_ffi_lib_lock(void) {
    pthread_mutex_lock(&g_lib_lock);
}

static void vael_ffi_lib_unlock(void) {
    pthread_mutex_unlock(&g_lib_lock);
}
#endif

/* Caller must hold g_lib_lock. */
static vael_ffi_cached_lib_t *vael_ffi_cached_lib_find(
    uint64_t owner_id,
    const uint8_t *path,
    size_t path_len
) {
    for (uint32_t i = 0; i < VAEL_FFI_MAX_CACHED_LIBS; i++) {
        vael_ffi_cached_lib_t *slot = &g_cached_libs[i];
        if (!slot->active || slot->pending_close != 0 || slot->owner_id != owner_id || slot->path_len != path_len) {
            continue;
        }
        if (path_len == 0) {
            return slot;
        }
        if (path && slot->path && memcmp(slot->path, path, path_len) == 0) {
            return slot;
        }
    }
    return NULL;
}

/* Caller must hold g_lib_lock. */
static vael_ffi_cached_lib_t *vael_ffi_cached_lib_free_slot(void) {
    for (uint32_t i = 0; i < VAEL_FFI_MAX_CACHED_LIBS; i++) {
        if (!g_cached_libs[i].active) {
            return &g_cached_libs[i];
        }
    }
    return NULL;
}

int32_t vael_ffi_lib_open_cached(
    uint64_t owner_id,
    const uint8_t *path,
    size_t path_len,
    uint64_t *out_handle,
    uint8_t *err_buf,
    size_t err_cap,
    size_t *err_len
) {
    if (owner_id == 0) {
        write_err("invalid library owner", err_buf, err_cap, err_len);
        return -1;
    }
    if (!out_handle) {
        write_err("out_handle is null", err_buf, err_cap, err_len);
        return -1;
    }
    if (path_len > 4096) {
        write_err("library path exceeds 4096-byte limit", err_buf, err_cap, err_len);
        return -1;
    }
    if (path_len > 0 && !path) {
        write_err("library path is null", err_buf, err_cap, err_len);
        return -1;
    }

    vael_ffi_lib_lock();
    vael_ffi_cached_lib_t *existing = vael_ffi_cached_lib_find(owner_id, path, path_len);
    if (existing) {
        existing->in_use++;
        *out_handle = existing->handle;
        vael_ffi_lib_unlock();
        return 0;
    }
    if (!vael_ffi_cached_lib_free_slot()) {
        vael_ffi_lib_unlock();
        write_err("too many cached libraries (max 128)", err_buf, err_cap, err_len);
        return -2;
    }
    vael_ffi_lib_unlock();

    uint64_t handle = 0;
    int32_t open_rc = vael_ffi_open(path, path_len, &handle, err_buf, err_cap, err_len);
    if (open_rc != 0) {
        return open_rc;
    }
    uint8_t is_self = (path_len == 0) ? (uint8_t)1 : (uint8_t)0;

    vael_ffi_lib_lock();
    existing = vael_ffi_cached_lib_find(owner_id, path, path_len);
    if (existing) {
        existing->in_use++;
        uint64_t existing_handle = existing->handle;
        vael_ffi_lib_unlock();
        vael_ffi_close(handle, is_self);
        *out_handle = existing_handle;
        return 0;
    }
    vael_ffi_cached_lib_t *slot = vael_ffi_cached_lib_free_slot();
    if (!slot) {
        vael_ffi_lib_unlock();
        write_err("too many cached libraries (max 128)", err_buf, err_cap, err_len);
        vael_ffi_close(handle, is_self);
        return -2;
    }
    char *path_copy = NULL;
    if (path_len > 0) {
        path_copy = (char *)malloc(path_len + 1);
        if (!path_copy) {
            vael_ffi_lib_unlock();
            write_err("out of memory", err_buf, err_cap, err_len);
            vael_ffi_close(handle, is_self);
            return -1;
        }
        memcpy(path_copy, path, path_len);
        path_copy[path_len] = '\0';
    }
    memset(slot, 0, sizeof(*slot));
    slot->active = 1;
    slot->is_self = is_self;
    slot->in_use = 1;
    slot->pending_close = 0;
    slot->owner_id = owner_id;
    slot->handle = handle;
    slot->path_len = path_len;
    slot->path = path_copy;
    vael_ffi_lib_unlock();

    *out_handle = handle;
    return 0;
}

void vael_ffi_lib_release_cached(uint64_t owner_id, uint64_t handle) {
    if (owner_id == 0 || handle == 0) return;

    uint64_t to_close = 0;
    uint8_t is_self = 0;
    int do_close = 0;

    vael_ffi_lib_lock();
    for (uint32_t i = 0; i < VAEL_FFI_MAX_CACHED_LIBS; i++) {
        vael_ffi_cached_lib_t *slot = &g_cached_libs[i];
        if (slot->active && slot->owner_id == owner_id && slot->handle == handle && slot->in_use > 0) {
            slot->in_use--;
            if (slot->in_use == 0 && slot->pending_close != 0) {
                to_close = slot->handle;
                is_self = slot->is_self;
                free(slot->path);
                memset(slot, 0, sizeof(*slot));
                do_close = 1;
            }
            break;
        }
    }
    vael_ffi_lib_unlock();

    if (do_close && !is_self && to_close != 0) {
        vael_ffi_close(to_close, is_self);
    }
}

int32_t vael_ffi_lib_close_cached(
    uint64_t owner_id,
    const uint8_t *path,
    size_t path_len
) {
    if (owner_id == 0) return -1;
    if (path_len > 0 && !path) return -1;

    vael_ffi_lib_lock();
    vael_ffi_cached_lib_t *slot = vael_ffi_cached_lib_find(owner_id, path, path_len);
    if (!slot) {
        vael_ffi_lib_unlock();
        return 1;
    }
    if (slot->in_use > 0) {
        slot->pending_close = 1;
        vael_ffi_lib_unlock();
        return 0;
    }
    uint64_t handle = slot->handle;
    uint8_t is_self = slot->is_self;
    free(slot->path);
    memset(slot, 0, sizeof(*slot));
    vael_ffi_lib_unlock();

    if (!is_self && handle != 0) {
        vael_ffi_close(handle, is_self);
    }
    return 0;
}

void vael_ffi_lib_close_for_owner(uint64_t owner_id) {
    if (owner_id == 0) return;

    uint64_t handles[VAEL_FFI_MAX_CACHED_LIBS];
    uint8_t is_selfs[VAEL_FFI_MAX_CACHED_LIBS];
    uint32_t count = 0;

    vael_ffi_lib_lock();
    for (uint32_t i = 0; i < VAEL_FFI_MAX_CACHED_LIBS; i++) {
        vael_ffi_cached_lib_t *slot = &g_cached_libs[i];
        if (slot->active && slot->owner_id == owner_id) {
            if (slot->in_use > 0) {
                slot->pending_close = 1;
                continue;
            }
            handles[count] = slot->handle;
            is_selfs[count] = slot->is_self;
            count++;
            free(slot->path);
            memset(slot, 0, sizeof(*slot));
        }
    }
    vael_ffi_lib_unlock();

    for (uint32_t i = 0; i < count; i++) {
        if (!is_selfs[i] && handles[i] != 0) {
            vael_ffi_close(handles[i], is_selfs[i]);
        }
    }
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

/* ============================================================================
 * 64-Slot C11 FFI Callback Trampoline Pool
 * ========================================================================== */

typedef int32_t (*vael_ffi_cb_dispatch_fn)(
    uint32_t slot_id,
    uint8_t ret_tag,
    const uint8_t *args_json,
    size_t args_json_len,
    uint64_t *out_bits,
    double *out_f64,
    void *user_ctx
);

typedef struct {
    uint8_t active;
    uint8_t ret_tag;
    uint32_t argc;
    uint8_t arg_tags[8];
    uint64_t owner_id;
    vael_ffi_cb_dispatch_fn dispatch_fn;
    void *user_ctx;
} vael_ffi_cb_slot_t;

typedef struct {
    vael_ffi_cb_dispatch_fn fn;
    void *user_ctx;
} vael_ffi_cb_dispatcher_entry_t;

typedef uint64_t (*vael_ffi_cb_trampoline_fn)(
    uintptr_t a0, uintptr_t a1, uintptr_t a2, uintptr_t a3,
    uintptr_t a4, uintptr_t a5, uintptr_t a6, uintptr_t a7
);

static vael_ffi_cb_slot_t g_cb_slots[VAEL_FFI_MAX_CALLBACKS];

static _Thread_local vael_ffi_cb_dispatcher_entry_t g_cb_dispatch_stack[VAEL_FFI_MAX_DISPATCH_DEPTH];
static _Thread_local uint32_t g_cb_dispatch_depth = 0;

#ifdef _WIN32
static INIT_ONCE g_cb_lock_once = INIT_ONCE_STATIC_INIT;
static CRITICAL_SECTION g_cb_lock;

static BOOL CALLBACK vael_ffi_cb_init_lock(PINIT_ONCE once, PVOID param, PVOID *ctx) {
    (void)once;
    (void)param;
    (void)ctx;
    InitializeCriticalSection(&g_cb_lock);
    return TRUE;
}

static void vael_ffi_cb_lock(void) {
    InitOnceExecuteOnce(&g_cb_lock_once, vael_ffi_cb_init_lock, NULL, NULL);
    EnterCriticalSection(&g_cb_lock);
}

static void vael_ffi_cb_unlock(void) {
    LeaveCriticalSection(&g_cb_lock);
}
#else
static pthread_mutex_t g_cb_lock = PTHREAD_MUTEX_INITIALIZER;

static void vael_ffi_cb_lock(void) {
    pthread_mutex_lock(&g_cb_lock);
}

static void vael_ffi_cb_unlock(void) {
    pthread_mutex_unlock(&g_cb_lock);
}
#endif

int32_t vael_ffi_cb_push_dispatcher(vael_ffi_cb_dispatch_fn fn, void *user_ctx) {
    if (!fn || g_cb_dispatch_depth >= VAEL_FFI_MAX_DISPATCH_DEPTH) {
        return -1;
    }
    g_cb_dispatch_stack[g_cb_dispatch_depth].fn = fn;
    g_cb_dispatch_stack[g_cb_dispatch_depth].user_ctx = user_ctx;
    g_cb_dispatch_depth++;
    return 0;
}

void vael_ffi_cb_pop_dispatcher(void) {
    if (g_cb_dispatch_depth > 0) {
        g_cb_dispatch_depth--;
        g_cb_dispatch_stack[g_cb_dispatch_depth].fn = NULL;
        g_cb_dispatch_stack[g_cb_dispatch_depth].user_ctx = NULL;
    }
}

typedef struct {
    char *buf;
    size_t cap;
    size_t len;
    int overflow;
} vael_ffi_json_buf_t;

static void vael_ffi_jb_push_char(vael_ffi_json_buf_t *jb, char c) {
    if (jb->len + 1 < jb->cap) {
        jb->buf[jb->len++] = c;
        jb->buf[jb->len] = '\0';
    } else {
        jb->overflow = 1;
    }
}

static void vael_ffi_jb_push_str(vael_ffi_json_buf_t *jb, const char *s) {
    while (*s) {
        if (jb->len + 1 < jb->cap) {
            jb->buf[jb->len++] = *s++;
        } else {
            jb->overflow = 1;
            break;
        }
    }
    if (jb->cap > 0) {
        jb->buf[jb->len] = '\0';
    }
}

static void vael_ffi_jb_push_json_cstr(vael_ffi_json_buf_t *jb, const char *s) {
    vael_ffi_jb_push_char(jb, '"');
    for (size_t i = 0; s[i] != '\0'; i++) {
        if (jb->overflow) {
            return;
        }
        unsigned char c = (unsigned char)s[i];
        if (c == '"') {
            vael_ffi_jb_push_str(jb, "\\\"");
        } else if (c == '\\') {
            vael_ffi_jb_push_str(jb, "\\\\");
        } else if (c == '\n') {
            vael_ffi_jb_push_str(jb, "\\n");
        } else if (c == '\r') {
            vael_ffi_jb_push_str(jb, "\\r");
        } else if (c == '\t') {
            vael_ffi_jb_push_str(jb, "\\t");
        } else if (c < 0x20) {
            char esc[8];
            snprintf(esc, sizeof(esc), "\\u%04x", (unsigned)c);
            vael_ffi_jb_push_str(jb, esc);
        } else {
            vael_ffi_jb_push_char(jb, (char)c);
        }
    }
    vael_ffi_jb_push_char(jb, '"');
}

static uint64_t vael_ffi_cb_dispatch_slot(
    uint32_t slot_id,
    uintptr_t a0, uintptr_t a1, uintptr_t a2, uintptr_t a3,
    uintptr_t a4, uintptr_t a5, uintptr_t a6, uintptr_t a7
) {
    if (slot_id == 0 || slot_id > VAEL_FFI_MAX_CALLBACKS) {
        return 0;
    }

    vael_ffi_cb_lock();
    vael_ffi_cb_slot_t slot = g_cb_slots[slot_id - 1];
    vael_ffi_cb_unlock();

    if (!slot.active) {
        return 0;
    }

    vael_ffi_cb_dispatch_fn fn = slot.dispatch_fn;
    void *ctx = slot.user_ctx;
    if (!fn) {
        if (g_cb_dispatch_depth == 0) {
            return 0;
        }
        fn = g_cb_dispatch_stack[g_cb_dispatch_depth - 1].fn;
        ctx = g_cb_dispatch_stack[g_cb_dispatch_depth - 1].user_ctx;
        if (!fn) {
            return 0;
        }
    }

    uintptr_t args[8] = { a0, a1, a2, a3, a4, a5, a6, a7 };
    uint32_t argc = slot.argc <= 8 ? slot.argc : 8;

    char json_buf[4096];
    json_buf[0] = '\0';
    vael_ffi_json_buf_t jb = { json_buf, sizeof(json_buf), 0, 0 };
    vael_ffi_jb_push_char(&jb, '[');

    for (uint32_t i = 0; i < argc; i++) {
        if (i > 0) {
            vael_ffi_jb_push_char(&jb, ',');
        }
        char num_buf[64];
        switch (slot.arg_tags[i]) {
            case TY_BOOL:
                vael_ffi_jb_push_str(&jb, (args[i] & 0xff) ? "true" : "false");
                break;
            case TY_CHAR:
            case TY_I8:
                snprintf(num_buf, sizeof(num_buf), "%d", (int)(int8_t)args[i]);
                vael_ffi_jb_push_str(&jb, num_buf);
                break;
            case TY_U8:
                snprintf(num_buf, sizeof(num_buf), "%u", (unsigned)(uint8_t)args[i]);
                vael_ffi_jb_push_str(&jb, num_buf);
                break;
            case TY_I16:
                snprintf(num_buf, sizeof(num_buf), "%d", (int)(int16_t)args[i]);
                vael_ffi_jb_push_str(&jb, num_buf);
                break;
            case TY_U16:
                snprintf(num_buf, sizeof(num_buf), "%u", (unsigned)(uint16_t)args[i]);
                vael_ffi_jb_push_str(&jb, num_buf);
                break;
            case TY_I32:
                snprintf(num_buf, sizeof(num_buf), "%lld", (long long)(int32_t)args[i]);
                vael_ffi_jb_push_str(&jb, num_buf);
                break;
            case TY_U32:
                snprintf(num_buf, sizeof(num_buf), "%llu", (unsigned long long)(uint32_t)args[i]);
                vael_ffi_jb_push_str(&jb, num_buf);
                break;
            case TY_I64:
                snprintf(num_buf, sizeof(num_buf), "\"%lld\"", (long long)(int64_t)args[i]);
                vael_ffi_jb_push_str(&jb, num_buf);
                break;
            case TY_U64:
            case TY_PTR:
                snprintf(num_buf, sizeof(num_buf), "\"%llu\"", (unsigned long long)(uint64_t)args[i]);
                vael_ffi_jb_push_str(&jb, num_buf);
                break;
            case TY_STR:
                if (args[i] == 0) {
                    vael_ffi_jb_push_str(&jb, "null");
                } else {
                    vael_ffi_jb_push_json_cstr(&jb, (const char *)args[i]);
                }
                break;
            default:
                vael_ffi_jb_push_str(&jb, "0");
                break;
        }
    }
    vael_ffi_jb_push_char(&jb, ']');
    if (jb.overflow != 0) {
        return 0;
    }

    uint64_t out_bits = 0;
    double out_f64 = 0.0;
    int32_t rc = fn(
        slot_id,
        slot.ret_tag,
        (const uint8_t *)json_buf,
        jb.len,
        &out_bits,
        &out_f64,
        ctx
    );
    (void)out_f64;
    if (rc != 0) {
        return 0;
    }

    switch (slot.ret_tag) {
        case TY_VOID: return 0;
        case TY_BOOL: return (out_bits & 0xff) ? 1 : 0;
        case TY_CHAR:
        case TY_I8:   return (uint64_t)(int64_t)(int8_t)(out_bits & 0xff);
        case TY_U8:   return (uint64_t)(uint8_t)(out_bits & 0xff);
        case TY_I16:  return (uint64_t)(int64_t)(int16_t)(out_bits & 0xffff);
        case TY_U16:  return (uint64_t)(uint16_t)(out_bits & 0xffff);
        case TY_I32:  return (uint64_t)(int64_t)(int32_t)(out_bits & 0xffffffffu);
        case TY_U32:  return (uint64_t)(uint32_t)(out_bits & 0xffffffffu);
        default:      return out_bits;
    }
}

#define VAEL_FFI_CB_TRAMPOLINE(N) \
static uint64_t vael_ffi_cb_trampoline_##N( \
    uintptr_t a0, uintptr_t a1, uintptr_t a2, uintptr_t a3, \
    uintptr_t a4, uintptr_t a5, uintptr_t a6, uintptr_t a7 \
) { \
    return vael_ffi_cb_dispatch_slot((uint32_t)((N) + 1), a0, a1, a2, a3, a4, a5, a6, a7); \
}

VAEL_FFI_CB_TRAMPOLINE(0)  VAEL_FFI_CB_TRAMPOLINE(1)  VAEL_FFI_CB_TRAMPOLINE(2)  VAEL_FFI_CB_TRAMPOLINE(3)
VAEL_FFI_CB_TRAMPOLINE(4)  VAEL_FFI_CB_TRAMPOLINE(5)  VAEL_FFI_CB_TRAMPOLINE(6)  VAEL_FFI_CB_TRAMPOLINE(7)
VAEL_FFI_CB_TRAMPOLINE(8)  VAEL_FFI_CB_TRAMPOLINE(9)  VAEL_FFI_CB_TRAMPOLINE(10) VAEL_FFI_CB_TRAMPOLINE(11)
VAEL_FFI_CB_TRAMPOLINE(12) VAEL_FFI_CB_TRAMPOLINE(13) VAEL_FFI_CB_TRAMPOLINE(14) VAEL_FFI_CB_TRAMPOLINE(15)
VAEL_FFI_CB_TRAMPOLINE(16) VAEL_FFI_CB_TRAMPOLINE(17) VAEL_FFI_CB_TRAMPOLINE(18) VAEL_FFI_CB_TRAMPOLINE(19)
VAEL_FFI_CB_TRAMPOLINE(20) VAEL_FFI_CB_TRAMPOLINE(21) VAEL_FFI_CB_TRAMPOLINE(22) VAEL_FFI_CB_TRAMPOLINE(23)
VAEL_FFI_CB_TRAMPOLINE(24) VAEL_FFI_CB_TRAMPOLINE(25) VAEL_FFI_CB_TRAMPOLINE(26) VAEL_FFI_CB_TRAMPOLINE(27)
VAEL_FFI_CB_TRAMPOLINE(28) VAEL_FFI_CB_TRAMPOLINE(29) VAEL_FFI_CB_TRAMPOLINE(30) VAEL_FFI_CB_TRAMPOLINE(31)
VAEL_FFI_CB_TRAMPOLINE(32) VAEL_FFI_CB_TRAMPOLINE(33) VAEL_FFI_CB_TRAMPOLINE(34) VAEL_FFI_CB_TRAMPOLINE(35)
VAEL_FFI_CB_TRAMPOLINE(36) VAEL_FFI_CB_TRAMPOLINE(37) VAEL_FFI_CB_TRAMPOLINE(38) VAEL_FFI_CB_TRAMPOLINE(39)
VAEL_FFI_CB_TRAMPOLINE(40) VAEL_FFI_CB_TRAMPOLINE(41) VAEL_FFI_CB_TRAMPOLINE(42) VAEL_FFI_CB_TRAMPOLINE(43)
VAEL_FFI_CB_TRAMPOLINE(44) VAEL_FFI_CB_TRAMPOLINE(45) VAEL_FFI_CB_TRAMPOLINE(46) VAEL_FFI_CB_TRAMPOLINE(47)
VAEL_FFI_CB_TRAMPOLINE(48) VAEL_FFI_CB_TRAMPOLINE(49) VAEL_FFI_CB_TRAMPOLINE(50) VAEL_FFI_CB_TRAMPOLINE(51)
VAEL_FFI_CB_TRAMPOLINE(52) VAEL_FFI_CB_TRAMPOLINE(53) VAEL_FFI_CB_TRAMPOLINE(54) VAEL_FFI_CB_TRAMPOLINE(55)
VAEL_FFI_CB_TRAMPOLINE(56) VAEL_FFI_CB_TRAMPOLINE(57) VAEL_FFI_CB_TRAMPOLINE(58) VAEL_FFI_CB_TRAMPOLINE(59)
VAEL_FFI_CB_TRAMPOLINE(60) VAEL_FFI_CB_TRAMPOLINE(61) VAEL_FFI_CB_TRAMPOLINE(62) VAEL_FFI_CB_TRAMPOLINE(63)

static const vael_ffi_cb_trampoline_fn g_cb_trampolines[VAEL_FFI_MAX_CALLBACKS] = {
    vael_ffi_cb_trampoline_0,  vael_ffi_cb_trampoline_1,  vael_ffi_cb_trampoline_2,  vael_ffi_cb_trampoline_3,
    vael_ffi_cb_trampoline_4,  vael_ffi_cb_trampoline_5,  vael_ffi_cb_trampoline_6,  vael_ffi_cb_trampoline_7,
    vael_ffi_cb_trampoline_8,  vael_ffi_cb_trampoline_9,  vael_ffi_cb_trampoline_10, vael_ffi_cb_trampoline_11,
    vael_ffi_cb_trampoline_12, vael_ffi_cb_trampoline_13, vael_ffi_cb_trampoline_14, vael_ffi_cb_trampoline_15,
    vael_ffi_cb_trampoline_16, vael_ffi_cb_trampoline_17, vael_ffi_cb_trampoline_18, vael_ffi_cb_trampoline_19,
    vael_ffi_cb_trampoline_20, vael_ffi_cb_trampoline_21, vael_ffi_cb_trampoline_22, vael_ffi_cb_trampoline_23,
    vael_ffi_cb_trampoline_24, vael_ffi_cb_trampoline_25, vael_ffi_cb_trampoline_26, vael_ffi_cb_trampoline_27,
    vael_ffi_cb_trampoline_28, vael_ffi_cb_trampoline_29, vael_ffi_cb_trampoline_30, vael_ffi_cb_trampoline_31,
    vael_ffi_cb_trampoline_32, vael_ffi_cb_trampoline_33, vael_ffi_cb_trampoline_34, vael_ffi_cb_trampoline_35,
    vael_ffi_cb_trampoline_36, vael_ffi_cb_trampoline_37, vael_ffi_cb_trampoline_38, vael_ffi_cb_trampoline_39,
    vael_ffi_cb_trampoline_40, vael_ffi_cb_trampoline_41, vael_ffi_cb_trampoline_42, vael_ffi_cb_trampoline_43,
    vael_ffi_cb_trampoline_44, vael_ffi_cb_trampoline_45, vael_ffi_cb_trampoline_46, vael_ffi_cb_trampoline_47,
    vael_ffi_cb_trampoline_48, vael_ffi_cb_trampoline_49, vael_ffi_cb_trampoline_50, vael_ffi_cb_trampoline_51,
    vael_ffi_cb_trampoline_52, vael_ffi_cb_trampoline_53, vael_ffi_cb_trampoline_54, vael_ffi_cb_trampoline_55,
    vael_ffi_cb_trampoline_56, vael_ffi_cb_trampoline_57, vael_ffi_cb_trampoline_58, vael_ffi_cb_trampoline_59,
    vael_ffi_cb_trampoline_60, vael_ffi_cb_trampoline_61, vael_ffi_cb_trampoline_62, vael_ffi_cb_trampoline_63
};

int32_t vael_ffi_cb_alloc(
    uint64_t owner_id,
    uint8_t ret_tag,
    const uint8_t *arg_tags,
    size_t arg_tags_len,
    uint32_t argc,
    vael_ffi_cb_dispatch_fn dispatch_fn,
    void *user_ctx,
    uint32_t *out_slot_id,
    uint64_t *out_fn_ptr,
    uint8_t *err_buf,
    size_t err_cap,
    size_t *err_len
) {
    if (owner_id == 0) {
        write_err("invalid callback owner", err_buf, err_cap, err_len);
        return -1;
    }
    if (!out_slot_id || !out_fn_ptr) {
        write_err("null callback output pointer", err_buf, err_cap, err_len);
        return -1;
    }
    if (argc > 8) {
        write_err("FFI callback exceeds supported argument count (max 8)", err_buf, err_cap, err_len);
        return -1;
    }
    if (!is_valid_type(ret_tag)) {
        write_err("unsupported callback return type", err_buf, err_cap, err_len);
        return -1;
    }
    if (is_float_type(ret_tag)) {
        write_err("float/double FFI callbacks are not supported in zero-dep mode", err_buf, err_cap, err_len);
        return -1;
    }
    if (argc > 0 && (!arg_tags || arg_tags_len < (size_t)argc)) {
        write_err("missing callback argument tags", err_buf, err_cap, err_len);
        return -1;
    }
    for (uint32_t i = 0; i < argc; i++) {
        if (arg_tags[i] == TY_VOID) {
            write_err("void is not valid in callback argument position", err_buf, err_cap, err_len);
            return -1;
        }
        if (!is_valid_type(arg_tags[i])) {
            write_err("unsupported callback argument type", err_buf, err_cap, err_len);
            return -1;
        }
        if (is_float_type(arg_tags[i])) {
            write_err("float/double FFI callbacks are not supported in zero-dep mode", err_buf, err_cap, err_len);
            return -1;
        }
    }

    vael_ffi_cb_lock();
    for (uint32_t i = 0; i < VAEL_FFI_MAX_CALLBACKS; i++) {
        if (!g_cb_slots[i].active) {
            memset(&g_cb_slots[i], 0, sizeof(g_cb_slots[i]));
            g_cb_slots[i].active = 1;
            g_cb_slots[i].ret_tag = ret_tag;
            g_cb_slots[i].argc = argc;
            for (uint32_t j = 0; j < argc; j++) {
                g_cb_slots[i].arg_tags[j] = arg_tags[j];
            }
            g_cb_slots[i].owner_id = owner_id;
            g_cb_slots[i].dispatch_fn = dispatch_fn;
            g_cb_slots[i].user_ctx = user_ctx;
            vael_ffi_cb_unlock();

            *out_slot_id = i + 1;
            *out_fn_ptr = (uint64_t)(uintptr_t)g_cb_trampolines[i];
            return 0;
        }
    }
    vael_ffi_cb_unlock();

    write_err("FFI callback pool exhausted (max 64)", err_buf, err_cap, err_len);
    return -2;
}

int32_t vael_ffi_cb_free(uint64_t owner_id, uint32_t slot_id) {
    if (slot_id == 0 || slot_id > VAEL_FFI_MAX_CALLBACKS) {
        return -1;
    }
    vael_ffi_cb_lock();
    vael_ffi_cb_slot_t *slot = &g_cb_slots[slot_id - 1];
    if (!slot->active || slot->owner_id != owner_id) {
        vael_ffi_cb_unlock();
        return -1;
    }
    memset(slot, 0, sizeof(*slot));
    vael_ffi_cb_unlock();
    return 0;
}

int32_t vael_ffi_cb_free_by_ptr(uint64_t owner_id, uint64_t fn_ptr) {
    if (fn_ptr == 0) {
        return -1;
    }
    int32_t idx = -1;
    for (uint32_t i = 0; i < VAEL_FFI_MAX_CALLBACKS; i++) {
        if ((uint64_t)(uintptr_t)g_cb_trampolines[i] == fn_ptr) {
            idx = (int32_t)i;
            break;
        }
    }
    if (idx < 0) {
        return -1;
    }
    vael_ffi_cb_lock();
    vael_ffi_cb_slot_t *slot = &g_cb_slots[idx];
    if (!slot->active || slot->owner_id != owner_id) {
        vael_ffi_cb_unlock();
        return -1;
    }
    memset(slot, 0, sizeof(*slot));
    vael_ffi_cb_unlock();
    return 0;
}

void vael_ffi_cb_free_for_owner(uint64_t owner_id) {
    vael_ffi_cb_lock();
    for (uint32_t i = 0; i < VAEL_FFI_MAX_CALLBACKS; i++) {
        if (g_cb_slots[i].active && g_cb_slots[i].owner_id == owner_id) {
            memset(&g_cb_slots[i], 0, sizeof(g_cb_slots[i]));
        }
    }
    vael_ffi_cb_unlock();
}
