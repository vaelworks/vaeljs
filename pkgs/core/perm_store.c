#ifndef _GNU_SOURCE
#define _GNU_SOURCE 1
#endif
#ifndef _POSIX_C_SOURCE
#define _POSIX_C_SOURCE 200809L
#endif
#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <stdio.h>
#include <stdatomic.h>
#if !defined(_WIN32)
#include <errno.h>
#include <fcntl.h>
#include <sys/stat.h>
#endif
#if !defined(_WIN32)
#include <dlfcn.h>
#endif

#if defined(_WIN32)
#include <winsock2.h>
#include <windows.h>
static INIT_ONCE g_lock_once = INIT_ONCE_STATIC_INIT;
static CRITICAL_SECTION g_lock;

static BOOL CALLBACK init_lock_cb(PINIT_ONCE once, PVOID param, PVOID *ctx) {
    (void)once;
    (void)param;
    (void)ctx;
    InitializeCriticalSection(&g_lock);
    return TRUE;
}

static void lock_store(void) {
    InitOnceExecuteOnce(&g_lock_once, init_lock_cb, NULL, NULL);
    EnterCriticalSection(&g_lock);
}

static void unlock_store(void) {
    LeaveCriticalSection(&g_lock);
}
#else
#include <pthread.h>
#include <signal.h>
#include <unistd.h>
static pthread_mutex_t g_lock = PTHREAD_MUTEX_INITIALIZER;

static void lock_store(void) {
    pthread_mutex_lock(&g_lock);
}

static void unlock_store(void) {
    pthread_mutex_unlock(&g_lock);
}
#endif

typedef struct {
    uint64_t id;
    /* Atomic payload pointer/length: the async-signal-safe wipe path
       reads these without the store lock, so publication order (data
       first, then len, with release stores under `g_in_mutation`)
       guarantees a signal can never wipe `old_len` bytes into a
       smaller replacement buffer. */
    _Atomic(uint8_t *) data;
    _Atomic(size_t) len;
    uint32_t quick_flags;
    uint64_t secret_vault_slot;
} PermSlot;

static PermSlot *g_slots = NULL;
static size_t g_cap = 0;
static uint64_t g_next_id = 1;

/* Set while a slot mutation (insert publish, replace swap, remove) is
   in flight under the store lock. The signal handler checks it and
   skips wiping rather than race a half-published slot. */
#if !defined(_WIN32)
static volatile sig_atomic_t g_in_mutation = 0;
#else
static volatile int g_in_mutation = 0;
#endif

/* Secure zeroization (process-stop hardening): every perm-store buffer
   is wiped with a compiler-/optimizer-proof wipe before it is freed, and
   all live buffers are wiped on normal exit (`atexit`) and on
   SIGINT/SIGTERM. The signal path deliberately takes no lock (a signal
   may interrupt a lock holder) and wipes through the unlocked loop. */
static void vael_secure_zero(void *ptr, size_t len) {
    if (ptr == NULL || len == 0) return;
#if defined(_WIN32)
    SecureZeroMemory(ptr, len);
#elif defined(__linux__) || defined(__FreeBSD__) || defined(__NetBSD__) || defined(__OpenBSD__) || defined(__DragonFly__)
    explicit_bzero(ptr, len);
#else
    volatile unsigned char *p = (volatile unsigned char *)ptr;
    for (size_t i = 0; i < len; i++) p[i] = 0;
#endif
}

#if !defined(_WIN32)
/* Async-signal-safe wipe: a pure volatile byte loop (unlike
   `explicit_bzero`, which is not guaranteed async-signal-safe). */
static void vael_signal_zero(void *ptr, size_t len) {
    if (ptr == NULL || len == 0) return;
    volatile unsigned char *p = (volatile unsigned char *)ptr;
    for (size_t i = 0; i < len; i++) p[i] = 0;
}

static void vael_perm_zero_all_signal(void) {
    if (g_in_mutation != 0) return;
    for (size_t i = 0; i < g_cap; i++) {
        uint8_t *data = atomic_load_explicit(&g_slots[i].data, memory_order_acquire);
        size_t len = atomic_load_explicit(&g_slots[i].len, memory_order_acquire);
        if (g_slots[i].id != 0 && data != NULL) {
            vael_signal_zero(data, len);
        }
    }
}
#endif

static void vael_perm_zero_all_unlocked(void) {
    for (size_t i = 0; i < g_cap; i++) {
        uint8_t *data = atomic_load_explicit(&g_slots[i].data, memory_order_acquire);
        size_t len = atomic_load_explicit(&g_slots[i].len, memory_order_acquire);
        if (g_slots[i].id != 0 && data != NULL) {
            vael_secure_zero(data, len);
        }
    }
}

void vael_perm_store_zero_all_on_exit(void) {
    lock_store();
    vael_perm_zero_all_unlocked();
    unlock_store();
}

#if defined(_WIN32)
static INIT_ONCE g_exit_hooks_once = INIT_ONCE_STATIC_INIT;
static BOOL CALLBACK vael_exit_hooks_init_cb(PINIT_ONCE once, PVOID param, PVOID *ctx) {
    (void)once; (void)param; (void)ctx;
    atexit(vael_perm_store_zero_all_on_exit);
    return TRUE;
}
static void vael_ensure_exit_hooks(void) {
    InitOnceExecuteOnce(&g_exit_hooks_once, vael_exit_hooks_init_cb, NULL, NULL);
}
#else
static struct sigaction g_prev_sigint_sa;
static struct sigaction g_prev_sigterm_sa;
static void vael_perm_signal_handler(int sig) {
    struct sigaction *prev = (sig == SIGTERM) ? &g_prev_sigterm_sa : &g_prev_sigint_sa;
    void (*prev_handler)(int) = prev->sa_handler;
    if (prev_handler == SIG_IGN) {
        /* The signal was meant to be ignored: respect that instead of
           terminating the process (and never wipe on an ignored signal). */
        return;
    }
    /* Only wipe when the previous disposition will terminate the process
       (SIG_DFL without a SA_SIGINFO handler). A custom handler, plain or
       SA_SIGINFO, runs instead and the process may continue, so its
       secrets must survive. */
    if (prev_handler == SIG_DFL && (prev->sa_flags & SA_SIGINFO) == 0) {
        vael_perm_zero_all_signal();
    }
    sigaction(sig, prev, NULL);
    raise(sig);
    if (prev_handler == SIG_DFL) {
        _exit(128 + sig);
    }
}
static pthread_once_t g_exit_hooks_once = PTHREAD_ONCE_INIT;
static void vael_install_exit_hooks(void) {
    struct sigaction sa;
    struct sigaction old_act;
    memset(&sa, 0, sizeof(sa));
    sa.sa_handler = vael_perm_signal_handler;
    sigemptyset(&sa.sa_mask);
    sa.sa_flags = 0;
    /* Never override an explicit SIG_IGN disposition: record it as the
       previous action and leave the signal ignored. */
    if (sigaction(SIGINT, NULL, &old_act) == 0 && old_act.sa_handler == SIG_IGN) {
        g_prev_sigint_sa = old_act;
    } else {
        sigaction(SIGINT, &sa, &g_prev_sigint_sa);
    }
    if (sigaction(SIGTERM, NULL, &old_act) == 0 && old_act.sa_handler == SIG_IGN) {
        g_prev_sigterm_sa = old_act;
    } else {
        sigaction(SIGTERM, &sa, &g_prev_sigterm_sa);
    }
    atexit(vael_perm_store_zero_all_on_exit);
}
static void vael_ensure_exit_hooks(void) {
    pthread_once(&g_exit_hooks_once, vael_install_exit_hooks);
}
#endif



/* Optional runtime-loaded libzstd: the host ops for node:zlib zstd use
   these shims so no link-time dependency is introduced. When libzstd is
   unavailable every entry point reports failure and callers fall back to
   the pure-JS raw-block codec. All function pointers (and reusable
   compression/decompression contexts) are resolved/created once inside
   the pthread_once initializer -- never per call. The reusable contexts
   are only touched under lock_store(), so concurrent callers serialize. */
typedef size_t (*VaelZstdDecompressFn)(void *, size_t, const void *, size_t);
typedef size_t (*VaelZstdCompressFn)(void *, size_t, const void *, size_t);
typedef unsigned (*VaelZstdIsErrorFn)(size_t);
typedef unsigned long long (*VaelZstdFrameSizeFn)(const void *, size_t);
typedef size_t (*VaelZstdBoundFn)(size_t);
typedef void *(*VaelZstdCreateCCtxFn)(void);
typedef size_t (*VaelZstdFreeCCtxFn)(void *);
typedef size_t (*VaelZstdCompressCCtxFn)(void *, void *, size_t, const void *, size_t, int);
typedef void *(*VaelZstdCreateDCtxFn)(void);
typedef size_t (*VaelZstdFreeDCtxFn)(void *);
typedef size_t (*VaelZstdDecompressDCtxFn)(void *, void *, size_t, const void *, size_t);

static VaelZstdDecompressFn vael_zstd_decompress_fn = NULL;
static VaelZstdCompressFn vael_zstd_compress_fn = NULL;
static VaelZstdIsErrorFn vael_zstd_is_error_fn = NULL;
static VaelZstdFrameSizeFn vael_zstd_frame_size_fn = NULL;
static VaelZstdBoundFn vael_zstd_bound_fn = NULL;
static VaelZstdCreateCCtxFn vael_zstd_create_c_fn = NULL;
static VaelZstdFreeCCtxFn vael_zstd_free_c_fn = NULL;
static VaelZstdCompressCCtxFn vael_zstd_compress_cc_fn = NULL;
static VaelZstdCreateDCtxFn vael_zstd_create_d_fn = NULL;
static VaelZstdFreeDCtxFn vael_zstd_free_d_fn = NULL;
static VaelZstdDecompressDCtxFn vael_zstd_decompress_dc_fn = NULL;
static void *vael_zstd_cctx = NULL;
static void *vael_zstd_dctx = NULL;

static void *vael_zstd_resolve_sym(void *h, const char *name) {
    if (h == NULL) return NULL;
#if defined(_WIN32)
    return (void *)GetProcAddress((HMODULE)h, name);
#else
    return dlsym(h, name);
#endif
}

static void vael_zstd_resolve_all(void *h) {
    vael_zstd_decompress_fn = (VaelZstdDecompressFn)vael_zstd_resolve_sym(h, "ZSTD_decompress");
    vael_zstd_compress_fn = (VaelZstdCompressFn)vael_zstd_resolve_sym(h, "ZSTD_compress");
    vael_zstd_is_error_fn = (VaelZstdIsErrorFn)vael_zstd_resolve_sym(h, "ZSTD_isError");
    vael_zstd_frame_size_fn = (VaelZstdFrameSizeFn)vael_zstd_resolve_sym(h, "ZSTD_getFrameContentSize");
    vael_zstd_bound_fn = (VaelZstdBoundFn)vael_zstd_resolve_sym(h, "ZSTD_compressBound");
    vael_zstd_create_c_fn = (VaelZstdCreateCCtxFn)vael_zstd_resolve_sym(h, "ZSTD_createCCtx");
    vael_zstd_free_c_fn = (VaelZstdFreeCCtxFn)vael_zstd_resolve_sym(h, "ZSTD_freeCCtx");
    vael_zstd_compress_cc_fn = (VaelZstdCompressCCtxFn)vael_zstd_resolve_sym(h, "ZSTD_compressCCtx");
    vael_zstd_create_d_fn = (VaelZstdCreateDCtxFn)vael_zstd_resolve_sym(h, "ZSTD_createDCtx");
    vael_zstd_free_d_fn = (VaelZstdFreeDCtxFn)vael_zstd_resolve_sym(h, "ZSTD_freeDCtx");
    vael_zstd_decompress_dc_fn = (VaelZstdDecompressDCtxFn)vael_zstd_resolve_sym(h, "ZSTD_decompressDCtx");
    if (vael_zstd_create_c_fn != NULL) vael_zstd_cctx = vael_zstd_create_c_fn();
    if (vael_zstd_create_d_fn != NULL) vael_zstd_dctx = vael_zstd_create_d_fn();
}

#if defined(_WIN32)
static void *vael_zstd_lib_handle_cached = NULL;
static INIT_ONCE vael_zstd_once = INIT_ONCE_STATIC_INIT;
static BOOL CALLBACK vael_zstd_init_cb(PINIT_ONCE once, PVOID param, PVOID *ctx) {
    (void)once;
    (void)param;
    (void)ctx;
    vael_zstd_lib_handle_cached = (void *)LoadLibraryA("zstd.dll");
    if (vael_zstd_lib_handle_cached != NULL) vael_zstd_resolve_all(vael_zstd_lib_handle_cached);
    return TRUE;
}
static void *vael_zstd_handle(void) {
    InitOnceExecuteOnce(&vael_zstd_once, vael_zstd_init_cb, NULL, NULL);
    return vael_zstd_lib_handle_cached;
}
#else
static pthread_once_t vael_zstd_once = PTHREAD_ONCE_INIT;
static void *vael_zstd_lib_handle = NULL;
static void vael_zstd_init_lib(void) {
    static const char *names[] = {
        "libzstd.so.1", "libzstd.so", "/usr/lib/libzstd.so.1",
        "/usr/lib/libzstd.dylib", "libzstd.dylib", NULL,
    };
    for (size_t i = 0; names[i] != NULL; i++) {
        vael_zstd_lib_handle = dlopen(names[i], RTLD_LAZY);
        if (vael_zstd_lib_handle != NULL) break;
    }
    if (vael_zstd_lib_handle != NULL) vael_zstd_resolve_all(vael_zstd_lib_handle);
}
static void *vael_zstd_handle(void) {
    pthread_once(&vael_zstd_once, vael_zstd_init_lib);
    return vael_zstd_lib_handle;
}
#endif

static int vael_zstd_ensure(void) {
    if (vael_zstd_handle() == NULL) return 0;
    return vael_zstd_decompress_fn != NULL && vael_zstd_compress_fn != NULL && vael_zstd_is_error_fn != NULL;
}

int32_t vael_core_zstd_decompress(const uint8_t *src, size_t src_len, uint8_t *dst, size_t dst_cap, size_t *out_len) {
    if (!vael_zstd_ensure()) return -1;
    size_t ret;
    if (vael_zstd_dctx != NULL && vael_zstd_decompress_dc_fn != NULL) {
        lock_store();
        ret = vael_zstd_decompress_dc_fn(vael_zstd_dctx, dst, dst_cap, src, src_len);
        unlock_store();
    } else {
        ret = vael_zstd_decompress_fn(dst, dst_cap, src, src_len);
    }
    if (vael_zstd_is_error_fn(ret)) return -2;
    if (ret > dst_cap) return -2;
    if (out_len != NULL) *out_len = ret;
    return 0;
}

int32_t vael_core_zstd_compress(const uint8_t *src, size_t src_len, uint8_t *dst, size_t dst_cap, size_t *out_len) {
    if (!vael_zstd_ensure()) return -1;
    size_t ret;
    if (vael_zstd_cctx != NULL && vael_zstd_compress_cc_fn != NULL) {
        /* Level 3 mirrors ZSTD_compress (ZSTD_CLEVEL_DEFAULT). */
        lock_store();
        ret = vael_zstd_compress_cc_fn(vael_zstd_cctx, dst, dst_cap, src, src_len, 3);
        unlock_store();
    } else {
        ret = vael_zstd_compress_fn(dst, dst_cap, src, src_len);
    }
    if (vael_zstd_is_error_fn(ret)) return -1;
    if (ret > dst_cap) return -2;
    if (out_len != NULL) *out_len = ret;
    return 0;
}

int64_t vael_core_zstd_frame_size(const uint8_t *src, size_t src_len) {
    (void)vael_zstd_handle();
    if (vael_zstd_frame_size_fn == NULL) return -1;
    unsigned long long v = vael_zstd_frame_size_fn(src, src_len);
    if (v == (unsigned long long)-1) return -1;
    if (v == (unsigned long long)-2) return -3;
    if (v > 134217728ull) return -3;
    return (int64_t)v;
}

uint64_t vael_core_zstd_bound(size_t src_len) {
    (void)vael_zstd_handle();
    if (vael_zstd_bound_fn == NULL) return 0;
    return (uint64_t)vael_zstd_bound_fn(src_len);
}


/* Optional runtime-loaded libcrypto (OpenSSL EVP SHA-256): streaming
   helpers so the host op can hash chunk-by-chunk with no joined buffer.
   Function pointers are cached once inside the pthread_once initializer.
   Symbols are the standard OpenSSL 1.1 & 3.x EVP entry points. */
typedef void *(*VaelEvpMdCtxNewFn)(void);
typedef void (*VaelEvpMdCtxFreeFn)(void *);
typedef const void *(*VaelEvpSha256Fn)(void);
typedef int (*VaelEvpDigestInitExFn)(void *, const void *, void *);
typedef int (*VaelEvpDigestUpdateFn)(void *, const void *, size_t);
typedef int (*VaelEvpDigestFinalExFn)(void *, uint8_t *, uint32_t *);

static VaelEvpMdCtxNewFn vael_crypto_new_fn = NULL;
static VaelEvpMdCtxFreeFn vael_crypto_free_fn = NULL;
static VaelEvpSha256Fn vael_crypto_sha256_fn = NULL;
static VaelEvpDigestInitExFn vael_crypto_init_ex_fn = NULL;
static VaelEvpDigestUpdateFn vael_crypto_update_fn = NULL;
static VaelEvpDigestFinalExFn vael_crypto_final_ex_fn = NULL;

static void *vael_crypto_resolve_sym(void *h, const char *name) {
    if (h == NULL) return NULL;
#if defined(_WIN32)
    return (void *)GetProcAddress((HMODULE)h, name);
#else
    return dlsym(h, name);
#endif
}

static void vael_crypto_resolve_all(void *h) {
    vael_crypto_new_fn = (VaelEvpMdCtxNewFn)vael_crypto_resolve_sym(h, "EVP_MD_CTX_new");
    vael_crypto_free_fn = (VaelEvpMdCtxFreeFn)vael_crypto_resolve_sym(h, "EVP_MD_CTX_free");
    vael_crypto_sha256_fn = (VaelEvpSha256Fn)vael_crypto_resolve_sym(h, "EVP_sha256");
    vael_crypto_init_ex_fn = (VaelEvpDigestInitExFn)vael_crypto_resolve_sym(h, "EVP_DigestInit_ex");
    vael_crypto_update_fn = (VaelEvpDigestUpdateFn)vael_crypto_resolve_sym(h, "EVP_DigestUpdate");
    vael_crypto_final_ex_fn = (VaelEvpDigestFinalExFn)vael_crypto_resolve_sym(h, "EVP_DigestFinal_ex");
}

static int vael_crypto_ready(void) {
    return vael_crypto_new_fn != NULL && vael_crypto_free_fn != NULL && vael_crypto_sha256_fn != NULL && vael_crypto_init_ex_fn != NULL && vael_crypto_update_fn != NULL && vael_crypto_final_ex_fn != NULL;
}

#if defined(_WIN32)
static void *vael_crypto_lib_handle_cached = NULL;
static INIT_ONCE vael_crypto_once = INIT_ONCE_STATIC_INIT;
static BOOL CALLBACK vael_crypto_init_cb(PINIT_ONCE once, PVOID param, PVOID *ctx) {
    (void)once;
    (void)param;
    (void)ctx;
    static const char *names[] = { "libcrypto-3-x64.dll", "libcrypto.dll", NULL };
    for (size_t i = 0; names[i] != NULL; i++) {
        vael_crypto_lib_handle_cached = (void *)LoadLibraryA(names[i]);
        if (vael_crypto_lib_handle_cached != NULL) break;
    }
    if (vael_crypto_lib_handle_cached != NULL) vael_crypto_resolve_all(vael_crypto_lib_handle_cached);
    return TRUE;
}
static void *vael_crypto_handle(void) {
    InitOnceExecuteOnce(&vael_crypto_once, vael_crypto_init_cb, NULL, NULL);
    return vael_crypto_lib_handle_cached;
}
#else
static pthread_once_t vael_crypto_once = PTHREAD_ONCE_INIT;
static void *vael_crypto_lib_handle = NULL;
static void vael_crypto_init_lib(void) {
    static const char *names[] = {
        "libcrypto.so.3", "libcrypto.so", "libcrypto.dylib", "/usr/lib/libcrypto.dylib", NULL,
    };
    for (size_t i = 0; names[i] != NULL; i++) {
        vael_crypto_lib_handle = dlopen(names[i], RTLD_LAZY);
        if (vael_crypto_lib_handle != NULL) break;
    }
    if (vael_crypto_lib_handle != NULL) vael_crypto_resolve_all(vael_crypto_lib_handle);
}
static void *vael_crypto_handle(void) {
    pthread_once(&vael_crypto_once, vael_crypto_init_lib);
    return vael_crypto_lib_handle;
}
#endif

void *vael_core_crypto_sha256_new(void) {
    (void)vael_crypto_handle();
    if (!vael_crypto_ready()) return NULL;
    void *ctx = vael_crypto_new_fn();
    if (ctx == NULL) return NULL;
    const void *md = vael_crypto_sha256_fn();
    if (md == NULL || vael_crypto_init_ex_fn(ctx, md, NULL) != 1) {
        vael_crypto_free_fn(ctx);
        return NULL;
    }
    return ctx;
}

int32_t vael_core_crypto_sha256_update(void *ctx, const uint8_t *data, size_t len) {
    if (ctx == NULL) return -1;
    if (len == 0) return 0;
    if (data == NULL) return -1;
    (void)vael_crypto_handle();
    if (!vael_crypto_ready()) return -1;
    return vael_crypto_update_fn(ctx, data, len) == 1 ? 0 : -1;
}

int32_t vael_core_crypto_sha256_final(void *ctx, uint8_t *out32) {
    if (ctx == NULL) return -1;
    (void)vael_crypto_handle();
    if (!vael_crypto_ready() || out32 == NULL) {
        if (vael_crypto_free_fn != NULL) vael_crypto_free_fn(ctx);
        return -1;
    }
    uint32_t out_len = 0;
    int rc = vael_crypto_final_ex_fn(ctx, out32, &out_len);
    vael_crypto_free_fn(ctx);
    if (rc != 1 || out_len != 32u) return -1;
    return 0;
}

void vael_core_crypto_sha256_free(void *ctx) {
    if (ctx == NULL) return;
    (void)vael_crypto_handle();
    if (vael_crypto_free_fn != NULL) vael_crypto_free_fn(ctx);
}

/* Optional runtime-loaded libz: native gzip/gunzip/deflate/inflate for
   node:zlib. Function pointers are cached once inside the pthread_once
   initializer. The minimal z_stream below matches the standard zlib ABI
   (verified against zlib.h: sizeof(z_stream) is passed to the Init2_
   entry points, which reject a mismatched size with Z_VERSION_ERROR). */
typedef struct VaelZStream {
    const uint8_t *next_in;
    uint32_t avail_in;
    unsigned long total_in;
    uint8_t *next_out;
    uint32_t avail_out;
    unsigned long total_out;
    const char *msg;
    void *state;
    void *zalloc;
    void *zfree;
    void *opaque;
    int32_t data_type;
    unsigned long adler;
    unsigned long reserved;
} VaelZStream;

typedef const char *(*VaelZlibVersionFn)(void);
typedef int (*VaelZlibDeflateInit2Fn)(VaelZStream *, int32_t, int32_t, int32_t, int32_t, int32_t, const char *, int32_t);
typedef int (*VaelZlibInflateInit2Fn)(VaelZStream *, int32_t, const char *, int32_t);
typedef int (*VaelZlibDeflateFn)(VaelZStream *, int32_t);
typedef int (*VaelZlibInflateFn)(VaelZStream *, int32_t);
typedef unsigned long (*VaelZlibDeflateBoundFn)(VaelZStream *, unsigned long);
typedef int (*VaelZlibEndFn)(VaelZStream *);

static VaelZlibVersionFn vael_zlib_version_fn = NULL;
static VaelZlibDeflateInit2Fn vael_zlib_deflate_init2_fn = NULL;
static VaelZlibDeflateFn vael_zlib_deflate_fn = NULL;
static VaelZlibEndFn vael_zlib_deflate_end_fn = NULL;
static VaelZlibDeflateBoundFn vael_zlib_deflate_bound_fn = NULL;
static VaelZlibInflateInit2Fn vael_zlib_inflate_init2_fn = NULL;
static VaelZlibInflateFn vael_zlib_inflate_fn = NULL;
static VaelZlibEndFn vael_zlib_inflate_end_fn = NULL;
static VaelZlibEndFn vael_zlib_inflate_reset_fn = NULL;
static VaelZlibEndFn vael_zlib_deflate_reset_fn = NULL;

/* zlib-ng native zng_stream: same field offsets as stock z_stream for
   every field this file touches (next_in/avail_in/total_in/next_out/
   avail_out/total_out), but total_* are size_t and adler is uint32_t,
   so sizeof(zng_stream) is 104 bytes on LP64, not the stock 112. */
typedef struct VaelZngStream {
    const uint8_t *next_in;
    uint32_t avail_in;
    size_t total_in;
    uint8_t *next_out;
    uint32_t avail_out;
    size_t total_out;
    const char *msg;
    void *state;
    void *zalloc;
    void *zfree;
    void *opaque;
    int data_type;
    uint32_t adler;
    unsigned long reserved;
} VaelZngStream;

/* Reusable cached z_streams (one deflate, one inflate), touched only
   under lock_store(). A matching (wbits[, level]) stream is rewound with
   deflateReset/inflateReset instead of Init2_/End per call, avoiding a
   ~256 KiB zlib state alloc/free on every chunk. Any error drops the
   cached stream (End + mark uninited) so it is never reused in a bad
   state; a failed Reset does the same and falls through to a fresh Init2_. */
static VaelZStream g_deflate_strm;
static int g_deflate_inited = 0;
static int32_t g_deflate_wbits = 0;
static int32_t g_deflate_level = 0;
static VaelZStream g_inflate_strm;
static int g_inflate_inited = 0;
static int32_t g_inflate_wbits = 0;
static int32_t g_zlib_stream_size = (int32_t)sizeof(VaelZStream);
static int g_zlib_is_ng = 0;

static int vael_zlib_sym_via_ng = 0;
static void *vael_zlib_resolve_sym(void *h, const char *name) {
    if (h == NULL) return NULL;
    void *sym;
#if defined(_WIN32)
    sym = (void *)GetProcAddress((HMODULE)h, name);
#else
    sym = dlsym(h, name);
#endif
    if (sym != NULL) return sym;
    /* zlib-ng native library exports the same ABI under zng_-prefixed
       names (and zlibng_version for zlibVersion). Its zng_stream is
       layout-compatible with VaelZStream for every field touched here,
       but sizeof(VaelZngStream) (104 on LP64) must be passed to the
       Init2_ entry points instead of sizeof(VaelZStream). */
    char ngname[64];
    if (strcmp(name, "zlibVersion") == 0) {
        snprintf(ngname, sizeof(ngname), "zlibng_version");
    } else {
        snprintf(ngname, sizeof(ngname), "zng_%s", name);
    }
#if defined(_WIN32)
    sym = (void *)GetProcAddress((HMODULE)h, ngname);
#else
    sym = dlsym(h, ngname);
#endif
    if (sym != NULL) vael_zlib_sym_via_ng = 1;
    return sym;
}

static void vael_zlib_resolve_all(void *h) {
    vael_zlib_sym_via_ng = 0;
    vael_zlib_version_fn = (VaelZlibVersionFn)vael_zlib_resolve_sym(h, "zlibVersion");
    vael_zlib_deflate_init2_fn = (VaelZlibDeflateInit2Fn)vael_zlib_resolve_sym(h, "deflateInit2_");
    vael_zlib_deflate_fn = (VaelZlibDeflateFn)vael_zlib_resolve_sym(h, "deflate");
    vael_zlib_deflate_end_fn = (VaelZlibEndFn)vael_zlib_resolve_sym(h, "deflateEnd");
    vael_zlib_deflate_bound_fn = (VaelZlibDeflateBoundFn)vael_zlib_resolve_sym(h, "deflateBound");
    vael_zlib_inflate_init2_fn = (VaelZlibInflateInit2Fn)vael_zlib_resolve_sym(h, "inflateInit2_");
    vael_zlib_inflate_fn = (VaelZlibInflateFn)vael_zlib_resolve_sym(h, "inflate");
    vael_zlib_inflate_end_fn = (VaelZlibEndFn)vael_zlib_resolve_sym(h, "inflateEnd");
    vael_zlib_inflate_reset_fn = (VaelZlibEndFn)vael_zlib_resolve_sym(h, "inflateReset");
    vael_zlib_deflate_reset_fn = (VaelZlibEndFn)vael_zlib_resolve_sym(h, "deflateReset");
    if (vael_zlib_version_fn != NULL) (void)vael_zlib_version_fn();
    g_zlib_is_ng = vael_zlib_sym_via_ng;
    g_zlib_stream_size = g_zlib_is_ng ? (int32_t)sizeof(VaelZngStream) : (int32_t)sizeof(VaelZStream);
}

/* Required entry points: without all of these the loaded library cannot
   serve compress or decompress, so the loader must keep trying the next
   candidate in names[] (e.g. fall back from a partial libz-ng to libz.so.1)
   instead of settling for a half-resolved handle. Optional symbols
   (deflateBound, *Reset) are deliberately not required here. */
static int vael_zlib_symbols_ok(void) {
    return vael_zlib_deflate_init2_fn != NULL && vael_zlib_deflate_fn != NULL
        && vael_zlib_deflate_end_fn != NULL && vael_zlib_inflate_init2_fn != NULL
        && vael_zlib_inflate_fn != NULL && vael_zlib_inflate_end_fn != NULL;
}

#if defined(_WIN32)
static void *vael_zlib_lib_handle_cached = NULL;
static INIT_ONCE vael_zlib_once = INIT_ONCE_STATIC_INIT;
static BOOL CALLBACK vael_zlib_init_cb(PINIT_ONCE once, PVOID param, PVOID *ctx) {
    (void)once;
    (void)param;
    (void)ctx;
    static const char *names[] = { "zlib1.dll", "zlib.dll", NULL };
    for (size_t i = 0; names[i] != NULL; i++) {
        vael_zlib_lib_handle_cached = (void *)LoadLibraryA(names[i]);
        if (vael_zlib_lib_handle_cached == NULL) continue;
        vael_zlib_resolve_all(vael_zlib_lib_handle_cached);
        if (vael_zlib_symbols_ok()) break;
        FreeLibrary((HMODULE)vael_zlib_lib_handle_cached);
        vael_zlib_lib_handle_cached = NULL;
        vael_zlib_resolve_all(NULL);
    }
    return TRUE;
}
static void *vael_zlib_handle(void) {
    InitOnceExecuteOnce(&vael_zlib_once, vael_zlib_init_cb, NULL, NULL);
    return vael_zlib_lib_handle_cached;
}
#else
static pthread_once_t vael_zlib_once = PTHREAD_ONCE_INIT;
static void *vael_zlib_lib_handle = NULL;
static void vael_zlib_init_lib(void) {
    static const char *names[] = {
        "libz-ng.so.2", "libz-ng.so", "libz.so.1", "libz.so", "/usr/lib/libz.so.1", "libz.dylib", "/usr/lib/libz.dylib", NULL,
    };
    for (size_t i = 0; names[i] != NULL; i++) {
        vael_zlib_lib_handle = dlopen(names[i], RTLD_LAZY);
        if (vael_zlib_lib_handle == NULL) continue;
        vael_zlib_resolve_all(vael_zlib_lib_handle);
        if (vael_zlib_symbols_ok()) break;
        /* Loaded but unusable (e.g. a libz-ng without the inf/def entry
           points): unload, clear the dangling symbol pointers, and try
           the next candidate name. */
        dlclose(vael_zlib_lib_handle);
        vael_zlib_lib_handle = NULL;
        vael_zlib_resolve_all(NULL);
    }
}
static void *vael_zlib_handle(void) {
    pthread_once(&vael_zlib_once, vael_zlib_init_lib);
    return vael_zlib_lib_handle;
}
#endif

static int32_t vael_zlib_window_bits(int32_t mode) {
    if (mode == 0) return -15;
    if (mode == 1) return 15;
    if (mode == 2) return 31;
    return 0;
}

int32_t vael_core_zlib_compress(const uint8_t *src, size_t src_len, int32_t mode, int32_t level, uint8_t *dst, size_t dst_cap, size_t *out_len) {
    (void)vael_zlib_handle();
    if (vael_zlib_deflate_init2_fn == NULL || vael_zlib_deflate_fn == NULL || vael_zlib_deflate_end_fn == NULL) return -1;
    int32_t window_bits = vael_zlib_window_bits(mode);
    if (window_bits == 0) return -2;
    if (level < -1 || level > 9) return -2;
    if (src_len > 0xffffffffu || dst_cap > 0xffffffffu) return -2;
    lock_store();
    if (g_deflate_inited) {
        if (!(g_deflate_wbits == window_bits && g_deflate_level == level && vael_zlib_deflate_reset_fn != NULL && vael_zlib_deflate_reset_fn(&g_deflate_strm) == 0)) {
            vael_zlib_deflate_end_fn(&g_deflate_strm);
            g_deflate_inited = 0;
        }
    }
    if (!g_deflate_inited) {
        memset(&g_deflate_strm, 0, sizeof(g_deflate_strm));
        if (vael_zlib_deflate_init2_fn(&g_deflate_strm, level, 8, window_bits, 8, 0, vael_zlib_version_fn != NULL ? vael_zlib_version_fn() : "1", g_zlib_stream_size) != 0) {
            g_deflate_inited = 0;
            unlock_store();
            return -2;
        }
        g_deflate_inited = 1;
        g_deflate_wbits = window_bits;
        g_deflate_level = level;
    }
    if (vael_zlib_deflate_bound_fn != NULL) {
        unsigned long bound = vael_zlib_deflate_bound_fn(&g_deflate_strm, (unsigned long)src_len);
        if (bound > (unsigned long)dst_cap) {
            unlock_store();
            return -3;
        }
    }
    g_deflate_strm.next_in = src;
    g_deflate_strm.avail_in = (uint32_t)src_len;
    g_deflate_strm.next_out = dst;
    g_deflate_strm.avail_out = (uint32_t)dst_cap;
    int rc = vael_zlib_deflate_fn(&g_deflate_strm, 4);
    unsigned long total_out = g_deflate_strm.total_out;
    int32_t result;
    if (rc == 1) {
        if (out_len != NULL) *out_len = (size_t)total_out;
        result = 0;
    } else if (rc == 0) {
        result = -3;
    } else {
        result = -2;
    }
    if (result != 0 || vael_zlib_deflate_reset_fn == NULL) {
        vael_zlib_deflate_end_fn(&g_deflate_strm);
        g_deflate_inited = 0;
    }
    unlock_store();
    return result;
}

int32_t vael_core_zlib_decompress(const uint8_t *src, size_t src_len, int32_t mode, uint8_t *dst, size_t dst_cap, size_t *out_len) {
    (void)vael_zlib_handle();
    if (vael_zlib_inflate_init2_fn == NULL || vael_zlib_inflate_fn == NULL || vael_zlib_inflate_end_fn == NULL) return -1;
    int32_t window_bits = vael_zlib_window_bits(mode);
    if (window_bits == 0) return -2;
    if (src_len > 0xffffffffu || dst_cap > 0xffffffffu) return -2;
    lock_store();
    if (g_inflate_inited) {
        if (!(g_inflate_wbits == window_bits && vael_zlib_inflate_reset_fn != NULL && vael_zlib_inflate_reset_fn(&g_inflate_strm) == 0)) {
            vael_zlib_inflate_end_fn(&g_inflate_strm);
            g_inflate_inited = 0;
        }
    }
    if (!g_inflate_inited) {
        memset(&g_inflate_strm, 0, sizeof(g_inflate_strm));
        if (vael_zlib_inflate_init2_fn(&g_inflate_strm, window_bits, vael_zlib_version_fn != NULL ? vael_zlib_version_fn() : "1", g_zlib_stream_size) != 0) {
            g_inflate_inited = 0;
            unlock_store();
            return -2;
        }
        g_inflate_inited = 1;
        g_inflate_wbits = window_bits;
    }
    g_inflate_strm.next_in = src;
    g_inflate_strm.avail_in = (uint32_t)src_len;
    g_inflate_strm.next_out = dst;
    g_inflate_strm.avail_out = (uint32_t)dst_cap;
    int32_t result = -2;
    unsigned long completed_out = 0;
    for (;;) {
        int rc = vael_zlib_inflate_fn(&g_inflate_strm, 0);
        if (rc == 1) {
            if (mode == 2 && g_inflate_strm.avail_in > 0 && vael_zlib_inflate_reset_fn != NULL) {
                if (g_inflate_strm.avail_out == 0) { result = -3; break; }
                completed_out += g_inflate_strm.total_out;
                if (vael_zlib_inflate_reset_fn(&g_inflate_strm) != 0) { result = -2; break; }
                continue;
            }
            if (out_len != NULL) *out_len = (size_t)(completed_out + g_inflate_strm.total_out);
            result = 0;
            break;
        }
        if (rc == 0) {
            if (g_inflate_strm.avail_out == 0) { result = -3; break; }
            if (g_inflate_strm.avail_in == 0) { result = -2; break; }
            continue;
        }
        if (rc == -5 && g_inflate_strm.avail_out == 0) result = -3;
        else result = -2;
        break;
    }
    if (result != 0 || vael_zlib_inflate_reset_fn == NULL) {
        vael_zlib_inflate_end_fn(&g_inflate_strm);
        g_inflate_inited = 0;
    }
    unlock_store();
    return result;
}

void vael_core_free_buf(uint64_t ptr) {
    if (ptr != 0) free((void *)(uintptr_t)ptr);
}

int32_t vael_core_crypto_sha256_update_ptr(void *ctx, uint64_t ptr, size_t len) {
    return vael_core_crypto_sha256_update(ctx, (const uint8_t *)(uintptr_t)ptr, len);
}

int32_t vael_core_zlib_compress_alloc(uint64_t src_ptr, size_t src_len, int32_t mode, int32_t level, uint64_t *out_ptr, size_t *out_len) {
    if (out_ptr == NULL || out_len == NULL) return -2;
    size_t cap = src_len + src_len / 8 + 65536;
    if (cap < src_len) return -2;
    for (;;) {
        uint8_t *dst = (uint8_t *)malloc(cap > 0 ? cap : 1);
        if (dst == NULL) return -2;
        size_t olen = 0;
        int32_t rc = vael_core_zlib_compress((const uint8_t *)(uintptr_t)src_ptr, src_len, mode, level, dst, cap, &olen);
        if (rc == 0) {
            *out_ptr = (uint64_t)(uintptr_t)dst;
            *out_len = olen;
            return 0;
        }
        free(dst);
        if (rc == -3 && cap < 134217728u) {
            cap *= 2;
            if (cap > 134217728u) cap = 134217728u;
            continue;
        }
        return rc;
    }
}

int32_t vael_core_zlib_decompress_alloc(uint64_t src_ptr, size_t src_len, int32_t mode, uint64_t *out_ptr, size_t *out_len) {
    if (out_ptr == NULL || out_len == NULL) return -2;
    if (src_len > 0xffffffffu) return -2;
    size_t cap = src_len * 4 + 65536;
    if (cap < 65536) cap = 65536;
    if (cap > 134217728u) cap = 134217728u;
    for (;;) {
        uint8_t *dst = (uint8_t *)malloc(cap > 0 ? cap : 1);
        if (dst == NULL) return -2;
        size_t olen = 0;
        int32_t rc = vael_core_zlib_decompress((const uint8_t *)(uintptr_t)src_ptr, src_len, mode, dst, cap, &olen);
        if (rc == 0) {
            *out_ptr = (uint64_t)(uintptr_t)dst;
            *out_len = olen;
            return 0;
        }
        free(dst);
        if (rc == -3 && cap < 134217728u) {
            cap *= 2;
            if (cap > 134217728u) cap = 134217728u;
            continue;
        }
        return rc;
    }
}

int32_t vael_core_zstd_compress_alloc(uint64_t src_ptr, size_t src_len, uint64_t *out_ptr, size_t *out_len) {
    if (out_ptr == NULL || out_len == NULL) return -2;
    uint64_t bound = vael_core_zstd_bound(src_len);
    if (bound == 0) return -1;
    if (bound > 134217728ull) return -2;
    uint8_t *dst = (uint8_t *)malloc((size_t)bound);
    if (dst == NULL) return -2;
    size_t olen = 0;
    int32_t rc = vael_core_zstd_compress((const uint8_t *)(uintptr_t)src_ptr, src_len, dst, (size_t)bound, &olen);
    if (rc != 0) {
        free(dst);
        return rc == -1 ? -1 : -2;
    }
    *out_ptr = (uint64_t)(uintptr_t)dst;
    *out_len = olen;
    return 0;
}

int32_t vael_core_zstd_decompress_alloc(uint64_t src_ptr, size_t src_len, size_t max_cap, uint64_t *out_ptr, size_t *out_len) {
    if (out_ptr == NULL || out_len == NULL) return -2;
    if (max_cap == 0 || max_cap > 134217728u) max_cap = 134217728u;
    int64_t frame = vael_core_zstd_frame_size((const uint8_t *)(uintptr_t)src_ptr, src_len);
    if (frame == -3) return -2;
    size_t cap;
    if (frame >= 0) {
        cap = (size_t)frame;
        if (cap > max_cap) return -2;
        if (cap == 0) cap = max_cap < 65536u ? max_cap : 65536u;
    } else {
        cap = max_cap;
    }
    uint8_t *dst = (uint8_t *)malloc(cap > 0 ? cap : 1);
    if (dst == NULL) return -2;
    size_t olen = 0;
    int32_t rc = vael_core_zstd_decompress((const uint8_t *)(uintptr_t)src_ptr, src_len, dst, cap, &olen);
    if (rc != 0) {
        free(dst);
        return rc == -1 ? -1 : -2;
    }
    *out_ptr = (uint64_t)(uintptr_t)dst;
    *out_len = olen;
    return 0;
}

int32_t vael_core_fs_read_alloc(const uint8_t *path, size_t path_len, uint64_t *out_ptr, size_t *out_len) {
#if defined(_WIN32)
    (void)path; (void)path_len; (void)out_ptr; (void)out_len;
    return -2;
#else
    if (path == NULL || out_ptr == NULL || out_len == NULL) return -1;
    if (path_len > 0 && memchr(path, '\0', path_len) != NULL) return -1;
    char *cpath = (char *)malloc(path_len + 1);
    if (cpath == NULL) return -1;
    if (path_len > 0) memcpy(cpath, path, path_len);
    cpath[path_len] = '\0';
    int fd = open(cpath, O_RDONLY | O_CLOEXEC | O_NONBLOCK);
    free(cpath);
    if (fd < 0) return -1;
    struct stat st;
    if (fstat(fd, &st) != 0) {
        close(fd);
        return -1;
    }
    if (!S_ISREG(st.st_mode)) {
        close(fd);
        return -3;
    }
    /* Zero-size regular files and virtual filesystems (/proc, /sys)
       report st_size == 0 regardless of readable content. Return -2 so
       the caller falls back to std.sys.Fs.read, which reads those
       streams correctly (and yields empty bytes for a truly empty
       regular file). Non-regular and oversized (>64 MiB) files return
       -3 instead, so the caller fails closed rather than falling back
       to an uncapped std.sys.Fs.read. */
    if (st.st_size == 0) {
        close(fd);
        return -2;
    }
    if (st.st_size < 0 || (uint64_t)st.st_size > 64ull * 1024ull * 1024ull) {
        close(fd);
        return -3;
    }
    size_t size = (size_t)st.st_size;
    uint8_t *buf = (uint8_t *)malloc(size);
    if (buf == NULL) {
        close(fd);
        return -1;
    }
    size_t got = 0;
    while (got < size) {
        ssize_t n = read(fd, buf + got, size - got);
        if (n < 0) {
            if (errno == EINTR) continue;
            free(buf);
            close(fd);
            return -1;
        }
        if (n == 0) break;
        got += (size_t)n;
    }
    close(fd);
    *out_ptr = (uint64_t)(uintptr_t)buf;
    *out_len = got;
    return 0;
#endif
}

int32_t vael_core_fs_write_ptr(const uint8_t *path, size_t path_len, uint64_t src_ptr, size_t src_len, int32_t append) {
#if defined(_WIN32)
    (void)path; (void)path_len; (void)src_ptr; (void)src_len; (void)append;
    return -2;
#else
    if (path == NULL) return -1;
    if (src_len > 0 && src_ptr == 0) return -1;
    if (path_len > 0 && memchr(path, '\0', path_len) != NULL) return -1;
    char *cpath = (char *)malloc(path_len + 1);
    if (cpath == NULL) return -1;
    if (path_len > 0) memcpy(cpath, path, path_len);
    cpath[path_len] = '\0';
    int fd = open(cpath, O_WRONLY | O_CREAT | O_CLOEXEC | (append ? O_APPEND : O_TRUNC), 0666);
    free(cpath);
    if (fd < 0) return -1;
    const uint8_t *src = (const uint8_t *)(uintptr_t)src_ptr;
    size_t sent = 0;
    while (sent < src_len) {
        ssize_t n = write(fd, src + sent, src_len - sent);
        if (n < 0) {
            if (errno == EINTR) continue;
            close(fd);
            return -1;
        }
        if (n == 0) {
            close(fd);
            return -1;
        }
        sent += (size_t)n;
    }
    if (close(fd) != 0) return -1;
    return 0;
#endif
}

/* Computes quick_flags from the exact serialized slot JSON produced by
   serialize_slot_config_json (keys read/write/env/net/run/ffi, each rule
   "allow", "deny", or an array). A shallow top-level object walk
   (string-aware, array-skipping) sets a bit only when that key's string
   value is exactly "allow", so AllowList entries containing
   allow-shaped text can never false-positive.
   bit0=read AllowAll, bit1=write AllowAll, bit2=run AllowAll,
   bit3=env AllowAll, bit4=net AllowAll, bit5=sys AllowAll. */
static size_t vael_perm_json_skip_ws(const uint8_t *s, size_t len, size_t i) {
    while (i < len && (s[i] == ' ' || s[i] == '\t' || s[i] == '\n' || s[i] == '\r')) i++;
    return i;
}

static size_t vael_perm_json_skip_string(const uint8_t *s, size_t len, size_t i, const uint8_t **out_start, size_t *out_len) {
    size_t start = i + 1;
    size_t j = start;
    while (j < len) {
        if (s[j] == '\\') { j += 2; continue; }
        if (s[j] == '"') break;
        j++;
    }
    if (out_start != NULL) *out_start = s + start;
    if (out_len != NULL) *out_len = j < len ? j - start : 0;
    return j < len ? j + 1 : len;
}

static uint32_t vael_perm_compute_quick_flags(const uint8_t *json, size_t len) {
    uint32_t flags = 0;
    if (json == NULL || len == 0) return 0;
    size_t i = vael_perm_json_skip_ws(json, len, 0);
    if (i >= len || json[i] != '{') return 0;
    i++;
    while (i < len) {
        i = vael_perm_json_skip_ws(json, len, i);
        if (i < len && json[i] == '}') break;
        if (i >= len || json[i] != '"') break;
        const uint8_t *kstart = NULL;
        size_t klen = 0;
        i = vael_perm_json_skip_string(json, len, i, &kstart, &klen);
        i = vael_perm_json_skip_ws(json, len, i);
        if (i < len && json[i] == ':') i++;
        i = vael_perm_json_skip_ws(json, len, i);
        int is_allow = 0;
        if (i < len && json[i] == '"') {
            const uint8_t *vstart = NULL;
            size_t vlen = 0;
            i = vael_perm_json_skip_string(json, len, i, &vstart, &vlen);
            is_allow = (vlen == 5 && vstart != NULL && memcmp(vstart, "allow", 5) == 0);
        } else if (i < len && (json[i] == '[' || json[i] == '{')) {
            int depth = 0;
            while (i < len) {
                if (json[i] == '"') { i = vael_perm_json_skip_string(json, len, i, NULL, NULL); continue; }
                if (json[i] == '[' || json[i] == '{') depth++;
                else if (json[i] == ']' || json[i] == '}') { depth--; i++; if (depth == 0) break; continue; }
                i++;
            }
        } else {
            while (i < len && json[i] != ',' && json[i] != '}') i++;
        }
        if (is_allow) {
            if (klen == 4 && memcmp(kstart, "read", 4) == 0) flags |= 1u;
            else if (klen == 5 && memcmp(kstart, "write", 5) == 0) flags |= 2u;
            else if (klen == 3 && memcmp(kstart, "run", 3) == 0) flags |= 4u;
            else if (klen == 3 && memcmp(kstart, "env", 3) == 0) flags |= 8u;
            else if (klen == 3 && memcmp(kstart, "net", 3) == 0) flags |= 16u;
            else if (klen == 3 && memcmp(kstart, "sys", 3) == 0) flags |= 32u;
        }
        i = vael_perm_json_skip_ws(json, len, i);
        if (i < len && json[i] == ',') { i++; continue; }
        if (i < len && json[i] == '}') break;
    }
    return flags;
}

static uint64_t vael_perm_extract_secret_vault_slot(const uint8_t *json, size_t len);

uint64_t vael_core_perm_store_insert(const uint8_t *json, size_t len) {
    vael_ensure_exit_hooks();
    uint8_t *copy = (uint8_t *)malloc(len > 0 ? len : 1);
    if (copy == NULL) {
        return 0;
    }
    if (len > 0 && json != NULL) {
        memcpy(copy, json, len);
    }
    uint32_t quick_flags = vael_perm_compute_quick_flags(copy, len);

    lock_store();
    g_in_mutation = 1;
    size_t idx = g_cap;
    for (size_t i = 0; i < g_cap; i++) {
        if (g_slots[i].id == 0) {
            idx = i;
            break;
        }
    }
    if (idx == g_cap) {
        size_t new_cap = g_cap == 0 ? 16 : g_cap * 2;
        PermSlot *grown = (PermSlot *)realloc(g_slots, new_cap * sizeof(PermSlot));
        if (grown == NULL) {
            g_in_mutation = 0;
            unlock_store();
            vael_secure_zero(copy, len);
            free(copy);
            return 0;
        }
        memset(grown + g_cap, 0, (new_cap - g_cap) * sizeof(PermSlot));
        g_slots = grown;
        g_cap = new_cap;
    }

    uint64_t id = g_next_id++;
    if (g_next_id == 0) {
        g_next_id = 1;
    }
    atomic_store_explicit(&g_slots[idx].len, (size_t)0, memory_order_release);
    atomic_store_explicit(&g_slots[idx].data, copy, memory_order_release);
    atomic_store_explicit(&g_slots[idx].len, len, memory_order_release);
    g_slots[idx].quick_flags = quick_flags;
    g_slots[idx].secret_vault_slot = vael_perm_extract_secret_vault_slot(copy, len);
    g_slots[idx].id = id;
    g_in_mutation = 0;
    unlock_store();
    return id;
}

int32_t vael_core_perm_store_get(uint64_t slot_id, uint8_t *out, size_t cap, size_t *out_len) {
    if (slot_id == 0) {
        if (out_len != NULL) {
            *out_len = 0;
        }
        return -1;
    }

    lock_store();
    for (size_t i = 0; i < g_cap; i++) {
        if (g_slots[i].id == slot_id) {
            size_t len = g_slots[i].len;
            if (out_len != NULL) {
                *out_len = len;
            }
            if (cap < len) {
                unlock_store();
                return -2;
            }
            if (len > 0 && out != NULL) {
                memcpy(out, g_slots[i].data, len);
            }
            unlock_store();
            return 0;
        }
    }
    unlock_store();
    if (out_len != NULL) {
        *out_len = 0;
    }
    return -1;
}


/* Extracts the top-level "secret_vault_slot" id from a serialized slot
   config with the same shallow, string-aware walk used for quick_flags
   (no allocation, no JSON DOM). Returns 0 when absent. */
static uint64_t vael_perm_extract_secret_vault_slot(const uint8_t *json, size_t len) {
    uint64_t vault = 0;
    if (json == NULL || len == 0) return 0;
    size_t i = vael_perm_json_skip_ws(json, len, 0);
    if (i >= len || json[i] != '{') return 0;
    i++;
    while (i < len) {
        i = vael_perm_json_skip_ws(json, len, i);
        if (i < len && json[i] == '}') break;
        if (i >= len || json[i] != '"') break;
        const uint8_t *kstart = NULL;
        size_t klen = 0;
        i = vael_perm_json_skip_string(json, len, i, &kstart, &klen);
        i = vael_perm_json_skip_ws(json, len, i);
        if (i < len && json[i] == ':') i++;
        i = vael_perm_json_skip_ws(json, len, i);
        int is_vault_key = (klen == 17 && kstart != NULL && memcmp(kstart, "secret_vault_slot", 17) == 0);
        if (i < len && json[i] == '"') {
            i = vael_perm_json_skip_string(json, len, i, NULL, NULL);
        } else if (i < len && (json[i] == '[' || json[i] == '{')) {
            int depth = 0;
            while (i < len) {
                if (json[i] == '"') { i = vael_perm_json_skip_string(json, len, i, NULL, NULL); continue; }
                if (json[i] == '[' || json[i] == '{') depth++;
                else if (json[i] == ']' || json[i] == '}') { depth--; i++; if (depth == 0) break; continue; }
                i++;
            }
        } else {
            uint64_t val = 0;
            int any = 0;
            while (i < len && json[i] >= '0' && json[i] <= '9') {
                val = val * 10 + (uint64_t)(json[i] - '0');
                i++;
                any = 1;
            }
            if (is_vault_key && any) vault = val;
            while (i < len && json[i] != ',' && json[i] != '}') i++;
        }
        i = vael_perm_json_skip_ws(json, len, i);
        if (i < len && json[i] == ',') { i++; continue; }
        if (i < len && json[i] == '}') break;
    }
    return vault;
}

int32_t vael_core_perm_store_has_secrets(uint64_t slot_id) {
    if (slot_id == 0) return 0;
    uint64_t vault_slot = 0;
    lock_store();
    for (size_t i = 0; i < g_cap; i++) {
        if (g_slots[i].id == slot_id) {
            vault_slot = g_slots[i].secret_vault_slot;
            break;
        }
    }
    if (vault_slot == 0) {
        unlock_store();
        return 0;
    }
    int32_t has = 0;
    for (size_t i = 0; i < g_cap; i++) {
        if (g_slots[i].id == vault_slot) {
            has = atomic_load_explicit(&g_slots[i].len, memory_order_acquire) > 0 ? 1 : 0;
            break;
        }
    }
    unlock_store();
    return has;
}

uint32_t vael_core_perm_store_quick_flags(uint64_t slot_id) {
    if (slot_id == 0) return 0;
    lock_store();
    for (size_t i = 0; i < g_cap; i++) {
        if (g_slots[i].id == slot_id) {
            uint32_t flags = g_slots[i].quick_flags;
            unlock_store();
            return flags;
        }
    }
    unlock_store();
    return 0;
}

void vael_core_perm_store_remove(uint64_t slot_id) {
    if (slot_id == 0) {
        return;
    }
    uint8_t *to_free = NULL;
    size_t to_free_len = 0;
    lock_store();
    g_in_mutation = 1;
    for (size_t i = 0; i < g_cap; i++) {
        if (g_slots[i].id == slot_id) {
            to_free = g_slots[i].data;
            to_free_len = g_slots[i].len;
            atomic_store_explicit(&g_slots[i].len, (size_t)0, memory_order_release);
            atomic_store_explicit(&g_slots[i].data, (uint8_t *)NULL, memory_order_release);
            g_slots[i].id = 0;
            g_slots[i].quick_flags = 0;
            g_slots[i].secret_vault_slot = 0;
            break;
        }
    }
    /* Zeroize + free strictly inside the lock with g_in_mutation still
       set, so a signal can never observe the freed buffer. */
    vael_secure_zero(to_free, to_free_len);
    free(to_free);
    g_in_mutation = 0;
    unlock_store();
}

/* Replaces the payload stored under an existing slot id (used by the
   pure-Blood secret vault blob, which must update in place). The old
   buffer is zeroized before being freed. Returns 0 on success. */
int32_t vael_core_perm_store_replace(uint64_t slot_id, const uint8_t *json, size_t len) {
    if (slot_id == 0) {
        return -1;
    }
    uint8_t *copy = (uint8_t *)malloc(len > 0 ? len : 1);
    if (copy == NULL) {
        return -1;
    }
    if (len > 0 && json != NULL) {
        memcpy(copy, json, len);
    }
    uint8_t *to_free = NULL;
    size_t to_free_len = 0;
    lock_store();
    g_in_mutation = 1;
    for (size_t i = 0; i < g_cap; i++) {
        if (g_slots[i].id == slot_id) {
            to_free = g_slots[i].data;
            to_free_len = g_slots[i].len;
            atomic_store_explicit(&g_slots[i].len, (size_t)0, memory_order_release);
            atomic_store_explicit(&g_slots[i].data, copy, memory_order_release);
            atomic_store_explicit(&g_slots[i].len, len, memory_order_release);
            g_slots[i].quick_flags = vael_perm_compute_quick_flags(copy, len);
            g_slots[i].secret_vault_slot = vael_perm_extract_secret_vault_slot(copy, len);
            break;
        }
    }
    /* Zeroize + free strictly inside the lock with g_in_mutation still
       set, so a signal can never observe a freed buffer. */
    if (to_free != NULL) {
        vael_secure_zero(to_free, to_free_len);
        free(to_free);
        g_in_mutation = 0;
        unlock_store();
        return 0;
    }
    vael_secure_zero(copy, len);
    free(copy);
    g_in_mutation = 0;
    unlock_store();
    return -1;
}

typedef struct {
    uint64_t id;
    uint64_t owner_slot;
    int32_t fd;
    uint16_t port;
    uint8_t is_ipv6;
} UdpSlot;

static UdpSlot *g_udp_slots = NULL;
static size_t g_udp_cap = 0;
static uint64_t g_next_udp_id = 1;

uint64_t vael_core_udp_insert(uint64_t owner_slot, int32_t fd, uint16_t port, uint8_t is_ipv6) {
    if (owner_slot == 0) {
        return 0;
    }
    lock_store();
    size_t idx = g_udp_cap;
    for (size_t i = 0; i < g_udp_cap; i++) {
        if (g_udp_slots[i].id == 0) {
            idx = i;
            break;
        }
    }
    if (idx == g_udp_cap) {
        size_t new_cap = g_udp_cap == 0 ? 16 : g_udp_cap * 2;
        UdpSlot *grown = (UdpSlot *)realloc(g_udp_slots, new_cap * sizeof(UdpSlot));
        if (grown == NULL) {
            unlock_store();
            return 0;
        }
        memset(grown + g_udp_cap, 0, (new_cap - g_udp_cap) * sizeof(UdpSlot));
        g_udp_slots = grown;
        g_udp_cap = new_cap;
    }

    uint64_t id = g_next_udp_id++;
    if (g_next_udp_id == 0) {
        g_next_udp_id = 1;
    }
    g_udp_slots[idx].id = id;
    g_udp_slots[idx].owner_slot = owner_slot;
    g_udp_slots[idx].fd = fd;
    g_udp_slots[idx].port = port;
    g_udp_slots[idx].is_ipv6 = is_ipv6;
    unlock_store();
    return id;
}

int32_t vael_core_udp_get(uint64_t owner_slot, uint64_t id, int32_t *out_fd, uint16_t *out_port, uint8_t *out_is_ipv6) {
    if (owner_slot == 0 || id == 0) {
        return -1;
    }
    lock_store();
    for (size_t i = 0; i < g_udp_cap; i++) {
        if (g_udp_slots[i].id == id && g_udp_slots[i].owner_slot == owner_slot) {
            if (out_fd != NULL) {
                *out_fd = g_udp_slots[i].fd;
            }
            if (out_port != NULL) {
                *out_port = g_udp_slots[i].port;
            }
            if (out_is_ipv6 != NULL) {
                *out_is_ipv6 = g_udp_slots[i].is_ipv6;
            }
            unlock_store();
            return 0;
        }
    }
    unlock_store();
    return -1;
}

int32_t vael_core_udp_remove(uint64_t owner_slot, uint64_t id, int32_t *out_fd, uint16_t *out_port, uint8_t *out_is_ipv6) {
    if (owner_slot == 0 || id == 0) {
        return -1;
    }
    lock_store();
    for (size_t i = 0; i < g_udp_cap; i++) {
        if (g_udp_slots[i].id == id && g_udp_slots[i].owner_slot == owner_slot) {
            if (out_fd != NULL) {
                *out_fd = g_udp_slots[i].fd;
            }
            if (out_port != NULL) {
                *out_port = g_udp_slots[i].port;
            }
            if (out_is_ipv6 != NULL) {
                *out_is_ipv6 = g_udp_slots[i].is_ipv6;
            }
            g_udp_slots[i].id = 0;
            g_udp_slots[i].owner_slot = 0;
            g_udp_slots[i].fd = -1;
            g_udp_slots[i].port = 0;
            g_udp_slots[i].is_ipv6 = 0;
            unlock_store();
            return 0;
        }
    }
    unlock_store();
    return -1;
}

int32_t vael_core_udp_pop_for_slot(uint64_t owner_slot, int32_t *out_fd, uint16_t *out_port, uint8_t *out_is_ipv6) {
    if (owner_slot == 0) {
        return -1;
    }
    lock_store();
    for (size_t i = 0; i < g_udp_cap; i++) {
        if (g_udp_slots[i].id != 0 && g_udp_slots[i].owner_slot == owner_slot) {
            if (out_fd != NULL) {
                *out_fd = g_udp_slots[i].fd;
            }
            if (out_port != NULL) {
                *out_port = g_udp_slots[i].port;
            }
            if (out_is_ipv6 != NULL) {
                *out_is_ipv6 = g_udp_slots[i].is_ipv6;
            }
            g_udp_slots[i].id = 0;
            g_udp_slots[i].owner_slot = 0;
            g_udp_slots[i].fd = -1;
            g_udp_slots[i].port = 0;
            g_udp_slots[i].is_ipv6 = 0;
            unlock_store();
            return 0;
        }
    }
    unlock_store();
    return -1;
}

void vael_core_udp_close_fd(int32_t fd) {
    if (fd < 0) {
        return;
    }
#if defined(_WIN32)
    closesocket((SOCKET)fd);
#else
    close(fd);
#endif
}

typedef struct {
    uint64_t id;
    uint64_t owner_slot;
    int32_t fd;
    uint16_t port;
    uint8_t net_target[128];
    size_t net_target_len;
} TcpListenerSlot;

static TcpListenerSlot *g_tcp_listeners = NULL;
static size_t g_tcp_listener_cap = 0;
static uint64_t g_next_tcp_listener_id = 1;

uint64_t vael_core_tcp_listener_insert(
    uint64_t owner_slot,
    int32_t fd,
    uint16_t port,
    const uint8_t *net_target,
    size_t net_target_len
) {
    if (owner_slot == 0) {
        return 0;
    }
    lock_store();
    size_t idx = g_tcp_listener_cap;
    for (size_t i = 0; i < g_tcp_listener_cap; i++) {
        if (g_tcp_listeners[i].id == 0) {
            idx = i;
            break;
        }
    }
    if (idx == g_tcp_listener_cap) {
        size_t new_cap = g_tcp_listener_cap == 0 ? 16 : g_tcp_listener_cap * 2;
        TcpListenerSlot *grown = (TcpListenerSlot *)realloc(g_tcp_listeners, new_cap * sizeof(TcpListenerSlot));
        if (grown == NULL) {
            unlock_store();
            return 0;
        }
        memset(grown + g_tcp_listener_cap, 0, (new_cap - g_tcp_listener_cap) * sizeof(TcpListenerSlot));
        g_tcp_listeners = grown;
        g_tcp_listener_cap = new_cap;
    }

    uint64_t id = g_next_tcp_listener_id++;
    if (g_next_tcp_listener_id == 0) {
        g_next_tcp_listener_id = 1;
    }
    g_tcp_listeners[idx].id = id;
    g_tcp_listeners[idx].owner_slot = owner_slot;
    g_tcp_listeners[idx].fd = fd;
    g_tcp_listeners[idx].port = port;
    size_t copy_len = net_target_len < (sizeof(g_tcp_listeners[idx].net_target) - 1)
        ? net_target_len
        : (sizeof(g_tcp_listeners[idx].net_target) - 1);
    if (copy_len > 0 && net_target != NULL) {
        memcpy(g_tcp_listeners[idx].net_target, net_target, copy_len);
    }
    g_tcp_listeners[idx].net_target[copy_len] = '\0';
    g_tcp_listeners[idx].net_target_len = copy_len;
    unlock_store();
    return id;
}

int32_t vael_core_tcp_listener_get(
    uint64_t owner_slot,
    uint64_t id,
    int32_t *out_fd,
    uint16_t *out_port,
    uint8_t *out_target,
    size_t out_target_cap,
    size_t *out_target_len
) {
    if (owner_slot == 0 || id == 0) {
        return -1;
    }
    lock_store();
    for (size_t i = 0; i < g_tcp_listener_cap; i++) {
        if (g_tcp_listeners[i].id == id && g_tcp_listeners[i].owner_slot == owner_slot) {
            if (out_fd != NULL) {
                *out_fd = g_tcp_listeners[i].fd;
            }
            if (out_port != NULL) {
                *out_port = g_tcp_listeners[i].port;
            }
            size_t tlen = g_tcp_listeners[i].net_target_len;
            size_t copy = tlen < out_target_cap ? tlen : out_target_cap;
            if (copy > 0 && out_target != NULL) {
                memcpy(out_target, g_tcp_listeners[i].net_target, copy);
            }
            if (out_target_len != NULL) {
                *out_target_len = copy;
            }
            unlock_store();
            return 0;
        }
    }
    unlock_store();
    return -1;
}

int32_t vael_core_tcp_listener_remove(uint64_t owner_slot, uint64_t id, int32_t *out_fd, uint16_t *out_port) {
    if (owner_slot == 0 || id == 0) {
        return -1;
    }
    lock_store();
    for (size_t i = 0; i < g_tcp_listener_cap; i++) {
        if (g_tcp_listeners[i].id == id && g_tcp_listeners[i].owner_slot == owner_slot) {
            if (out_fd != NULL) {
                *out_fd = g_tcp_listeners[i].fd;
            }
            if (out_port != NULL) {
                *out_port = g_tcp_listeners[i].port;
            }
            g_tcp_listeners[i].id = 0;
            g_tcp_listeners[i].owner_slot = 0;
            g_tcp_listeners[i].fd = -1;
            g_tcp_listeners[i].port = 0;
            g_tcp_listeners[i].net_target[0] = '\0';
            g_tcp_listeners[i].net_target_len = 0;
            unlock_store();
            return 0;
        }
    }
    unlock_store();
    return -1;
}

int32_t vael_core_tcp_listener_pop_for_slot(uint64_t owner_slot, int32_t *out_fd, uint16_t *out_port) {
    if (owner_slot == 0) {
        return -1;
    }
    lock_store();
    for (size_t i = 0; i < g_tcp_listener_cap; i++) {
        if (g_tcp_listeners[i].id != 0 && g_tcp_listeners[i].owner_slot == owner_slot) {
            if (out_fd != NULL) {
                *out_fd = g_tcp_listeners[i].fd;
            }
            if (out_port != NULL) {
                *out_port = g_tcp_listeners[i].port;
            }
            g_tcp_listeners[i].id = 0;
            g_tcp_listeners[i].owner_slot = 0;
            g_tcp_listeners[i].fd = -1;
            g_tcp_listeners[i].port = 0;
            g_tcp_listeners[i].net_target[0] = '\0';
            g_tcp_listeners[i].net_target_len = 0;
            unlock_store();
            return 0;
        }
    }
    unlock_store();
    return -1;
}

typedef struct {
    uint64_t id;
    uint64_t owner_slot;
    int32_t fd;
} TcpConnSlot;

static TcpConnSlot *g_tcp_conns = NULL;
static size_t g_tcp_conn_cap = 0;
static uint64_t g_next_tcp_conn_id = 1;

uint64_t vael_core_tcp_conn_insert(uint64_t owner_slot, int32_t fd) {
    if (owner_slot == 0) {
        return 0;
    }
    lock_store();
    size_t idx = g_tcp_conn_cap;
    for (size_t i = 0; i < g_tcp_conn_cap; i++) {
        if (g_tcp_conns[i].id == 0) {
            idx = i;
            break;
        }
    }
    if (idx == g_tcp_conn_cap) {
        size_t new_cap = g_tcp_conn_cap == 0 ? 16 : g_tcp_conn_cap * 2;
        TcpConnSlot *grown = (TcpConnSlot *)realloc(g_tcp_conns, new_cap * sizeof(TcpConnSlot));
        if (grown == NULL) {
            unlock_store();
            return 0;
        }
        memset(grown + g_tcp_conn_cap, 0, (new_cap - g_tcp_conn_cap) * sizeof(TcpConnSlot));
        g_tcp_conns = grown;
        g_tcp_conn_cap = new_cap;
    }

    uint64_t id = g_next_tcp_conn_id++;
    if (g_next_tcp_conn_id == 0) {
        g_next_tcp_conn_id = 1;
    }
    g_tcp_conns[idx].id = id;
    g_tcp_conns[idx].owner_slot = owner_slot;
    g_tcp_conns[idx].fd = fd;
    unlock_store();
    return id;
}

int32_t vael_core_tcp_conn_remove(uint64_t owner_slot, uint64_t id, int32_t *out_fd) {
    if (owner_slot == 0 || id == 0) {
        return -1;
    }
    lock_store();
    for (size_t i = 0; i < g_tcp_conn_cap; i++) {
        if (g_tcp_conns[i].id == id && g_tcp_conns[i].owner_slot == owner_slot) {
            if (out_fd != NULL) {
                *out_fd = g_tcp_conns[i].fd;
            }
            g_tcp_conns[i].id = 0;
            g_tcp_conns[i].owner_slot = 0;
            g_tcp_conns[i].fd = -1;
            unlock_store();
            return 0;
        }
    }
    unlock_store();
    return -1;
}

int32_t vael_core_tcp_conn_pop_for_slot(uint64_t owner_slot, int32_t *out_fd) {
    if (owner_slot == 0) {
        return -1;
    }
    lock_store();
    for (size_t i = 0; i < g_tcp_conn_cap; i++) {
        if (g_tcp_conns[i].id != 0 && g_tcp_conns[i].owner_slot == owner_slot) {
            if (out_fd != NULL) {
                *out_fd = g_tcp_conns[i].fd;
            }
            g_tcp_conns[i].id = 0;
            g_tcp_conns[i].owner_slot = 0;
            g_tcp_conns[i].fd = -1;
            unlock_store();
            return 0;
        }
    }
    unlock_store();
    return -1;
}

typedef struct {
    uint64_t id;
    uint64_t owner_slot;
    int32_t fd;
    uint8_t net_target[128];
    size_t net_target_len;
} TcpClientSlot;

static TcpClientSlot *g_tcp_clients = NULL;
static size_t g_tcp_client_cap = 0;
static uint64_t g_next_tcp_client_id = 1;

uint64_t vael_core_tcp_client_insert(
    uint64_t owner_slot,
    int32_t fd,
    const uint8_t *net_target,
    size_t net_target_len
) {
    if (owner_slot == 0) {
        return 0;
    }
    lock_store();
    size_t idx = g_tcp_client_cap;
    for (size_t i = 0; i < g_tcp_client_cap; i++) {
        if (g_tcp_clients[i].id == 0) {
            idx = i;
            break;
        }
    }
    if (idx == g_tcp_client_cap) {
        size_t new_cap = g_tcp_client_cap == 0 ? 16 : g_tcp_client_cap * 2;
        TcpClientSlot *grown = (TcpClientSlot *)realloc(g_tcp_clients, new_cap * sizeof(TcpClientSlot));
        if (grown == NULL) {
            unlock_store();
            return 0;
        }
        memset(grown + g_tcp_client_cap, 0, (new_cap - g_tcp_client_cap) * sizeof(TcpClientSlot));
        g_tcp_clients = grown;
        g_tcp_client_cap = new_cap;
    }

    uint64_t id = g_next_tcp_client_id++;
    if (g_next_tcp_client_id == 0) {
        g_next_tcp_client_id = 1;
    }
    g_tcp_clients[idx].id = id;
    g_tcp_clients[idx].owner_slot = owner_slot;
    g_tcp_clients[idx].fd = fd;
    size_t copy_len = net_target_len < (sizeof(g_tcp_clients[idx].net_target) - 1)
        ? net_target_len
        : (sizeof(g_tcp_clients[idx].net_target) - 1);
    if (copy_len > 0 && net_target != NULL) {
        memcpy(g_tcp_clients[idx].net_target, net_target, copy_len);
    }
    g_tcp_clients[idx].net_target[copy_len] = '\0';
    g_tcp_clients[idx].net_target_len = copy_len;
    unlock_store();
    return id;
}

int32_t vael_core_tcp_client_get(
    uint64_t owner_slot,
    uint64_t id,
    int32_t *out_fd,
    uint8_t *out_target,
    size_t out_target_cap,
    size_t *out_target_len
) {
    if (owner_slot == 0 || id == 0) {
        return -1;
    }
    lock_store();
    for (size_t i = 0; i < g_tcp_client_cap; i++) {
        if (g_tcp_clients[i].id == id && g_tcp_clients[i].owner_slot == owner_slot) {
            if (out_fd != NULL) {
                *out_fd = g_tcp_clients[i].fd;
            }
            size_t tlen = g_tcp_clients[i].net_target_len;
            size_t copy = tlen < out_target_cap ? tlen : out_target_cap;
            if (copy > 0 && out_target != NULL) {
                memcpy(out_target, g_tcp_clients[i].net_target, copy);
            }
            if (out_target_len != NULL) {
                *out_target_len = copy;
            }
            unlock_store();
            return 0;
        }
    }
    unlock_store();
    return -1;
}

int32_t vael_core_tcp_client_remove(uint64_t owner_slot, uint64_t id, int32_t *out_fd) {
    if (owner_slot == 0 || id == 0) {
        return -1;
    }
    lock_store();
    for (size_t i = 0; i < g_tcp_client_cap; i++) {
        if (g_tcp_clients[i].id == id && g_tcp_clients[i].owner_slot == owner_slot) {
            if (out_fd != NULL) {
                *out_fd = g_tcp_clients[i].fd;
            }
            g_tcp_clients[i].id = 0;
            g_tcp_clients[i].owner_slot = 0;
            g_tcp_clients[i].fd = -1;
            g_tcp_clients[i].net_target[0] = '\0';
            g_tcp_clients[i].net_target_len = 0;
            unlock_store();
            return 0;
        }
    }
    unlock_store();
    return -1;
}

int32_t vael_core_tcp_client_pop_for_slot(uint64_t owner_slot, int32_t *out_fd) {
    if (owner_slot == 0) {
        return -1;
    }
    lock_store();
    for (size_t i = 0; i < g_tcp_client_cap; i++) {
        if (g_tcp_clients[i].id != 0 && g_tcp_clients[i].owner_slot == owner_slot) {
            if (out_fd != NULL) {
                *out_fd = g_tcp_clients[i].fd;
            }
            g_tcp_clients[i].id = 0;
            g_tcp_clients[i].owner_slot = 0;
            g_tcp_clients[i].fd = -1;
            g_tcp_clients[i].net_target[0] = '\0';
            g_tcp_clients[i].net_target_len = 0;
            unlock_store();
            return 0;
        }
    }
    unlock_store();
    return -1;
}

/* ------------------------------------------------------------------ */
/* Direct native spawn (posix_spawn / fork+chdir+execve): synchronous */
/* and asynchronous (pollable handle table) process spawning.         */
/* Sync results are handed back through a result-slot table so the    */
/* Blood caller can read exact stdout/stderr sizes first and then     */
/* copy the bytes into exactly-sized buffers (no arbitrary cap).      */
/* Async handles mirror the TcpConnSlot table: owner_slot-keyed,      */
/* guarded by lock_store(), non-blocking stdout/stderr pipes.         */
#if !defined(_WIN32)
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <signal.h>
#include <spawn.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>
extern char **environ;

typedef struct {
    uint8_t *data;
    size_t len;
    size_t cap;
} VaelSpawnDyn;

static int vael_spawn_dyn_append_upto(VaelSpawnDyn *d, const uint8_t *src, size_t n, size_t cap_total) {
    if (d == NULL || n == 0) return 0;
    if (d->len >= cap_total) return 0;
    size_t allowed = cap_total - d->len;
    if (n > allowed) n = allowed;
    if (d->len + n > d->cap) {
        size_t new_cap = d->cap != 0 ? d->cap : 8192;
        while (new_cap < d->len + n) {
            if (new_cap > (size_t)-1 / 2) { new_cap = d->len + n; break; }
            new_cap *= 2;
        }
        uint8_t *grown = (uint8_t *)realloc(d->data, new_cap);
        if (grown == NULL) return -1;
        d->data = grown;
        d->cap = new_cap;
    }
    memcpy(d->data + d->len, src, n);
    d->len += n;
    return 0;
}

static int vael_spawn_make_pipe(int fds[2]) {
#if defined(__linux__)
    if (pipe2(fds, O_CLOEXEC) == 0) return 0;
#endif
    if (pipe(fds) != 0) return -1;
    for (int i = 0; i < 2; i++) {
        int fl = fcntl(fds[i], F_GETFD, 0);
        if (fl >= 0) (void)fcntl(fds[i], F_SETFD, fl | FD_CLOEXEC);
    }
    return 0;
}

static void vael_spawn_set_nonblock(int fd) {
    if (fd < 0) return;
    int fl = fcntl(fd, F_GETFL, 0);
    if (fl >= 0) (void)fcntl(fd, F_SETFL, fl | O_NONBLOCK);
}

/* Parent pipe writes must not be killed by SIGPIPE when the child
   exits early; install SIG_IGN exactly once for this process. */
static pthread_once_t vael_spawn_sigpipe_once = PTHREAD_ONCE_INIT;

static void vael_spawn_ignore_sigpipe_once(void) {
    (void)signal(SIGPIPE, SIG_IGN);
}

static void vael_spawn_ensure_sigpipe_ignored(void) {
    (void)pthread_once(&vael_spawn_sigpipe_once, vael_spawn_ignore_sigpipe_once);
}

static int64_t vael_spawn_now_ms(void) {
    struct timespec ts;
    if (clock_gettime(CLOCK_MONOTONIC, &ts) != 0) return 0;
    return (int64_t)ts.tv_sec * 1000 + (int64_t)(ts.tv_nsec / 1000000);
}

static char *vael_spawn_copy_bytes(const uint8_t *p, size_t len) {
    char *s = (char *)malloc(len + 1);
    if (s == NULL) return NULL;
    if (len > 0 && p != NULL) memcpy(s, p, len);
    s[len] = '\0';
    return s;
}

static void vael_spawn_free_vec(char **vec, int32_t count) {
    if (vec == NULL) return;
    for (int32_t i = 0; i < count; i++) {
        if (vec[i] != NULL) {
            vael_secure_zero(vec[i], strlen(vec[i]));
            free(vec[i]);
        }
    }
    free(vec);
}

/* Builds a NULL-terminated vector from a NUL-separated blob holding
   exactly `count` entries (each entry NUL-terminated in the blob). */
static int vael_spawn_build_vec(const uint8_t *blob, size_t blob_len, int32_t count, char ***out_vec) {
    *out_vec = NULL;
    if (count < 0) count = 0;
    char **vec = (char **)calloc((size_t)count + 1, sizeof(char *));
    if (vec == NULL) return -1;
    size_t off = 0;
    for (int32_t i = 0; i < count; i++) {
        size_t start = off;
        while (off < blob_len && blob[off] != 0) off++;
        vec[i] = vael_spawn_copy_bytes(blob != NULL ? blob + start : NULL, off - start);
        if (vec[i] == NULL) {
            vael_spawn_free_vec(vec, i);
            return -1;
        }
        if (off < blob_len) off++;
    }
    *out_vec = vec;
    return 0;
}

static int vael_spawn_has_slash(const char *s) {
    if (s == NULL) return 0;
    for (const char *p = s; *p != '\0'; p++) {
        if (*p == '/') return 1;
    }
    return 0;
}

static void vael_spawn_close_fd(int fd) {
    if (fd >= 0) close(fd);
}

/* Portable exec for the forked child (the GNU execvp variant is not portable). With a
   slash in `prog`, execve it directly; otherwise search PATH taken
   from envp, then the environment, then the default search path.
   Returns the errno of the failed exec (EACCES if any candidate was
   denied, mirroring execvp). Only called between fork and _exit. */
static int vael_spawn_exec_in_child(const char *prog, char **argv, char **envp) {
    if (prog == NULL) return ENOENT;
    if (vael_spawn_has_slash(prog)) {
        execve(prog, argv, envp);
        return errno;
    }
    const char *path_val = NULL;
    if (envp != NULL) {
        for (int i = 0; envp[i] != NULL; i++) {
            if (strncmp(envp[i], "PATH=", 5) == 0) { path_val = envp[i] + 5; break; }
        }
    }
    if (path_val == NULL) path_val = getenv("PATH");
    if (path_val == NULL) path_val = "/usr/bin:/bin";
    int last_errno = ENOENT;
    int saw_eacces = 0;
    const char *p = path_val;
    for (;;) {
        const char *colon = strchr(p, ':');
        size_t dir_len = colon != NULL ? (size_t)(colon - p) : strlen(p);
        size_t prog_len = strlen(prog);
        char *candidate = NULL;
        if (dir_len == 0) {
            candidate = (char *)malloc(prog_len + 3);
            if (candidate != NULL) {
                candidate[0] = '.';
                candidate[1] = '/';
                memcpy(candidate + 2, prog, prog_len + 1);
            }
        } else {
            candidate = (char *)malloc(dir_len + 1 + prog_len + 1);
            if (candidate != NULL) {
                memcpy(candidate, p, dir_len);
                candidate[dir_len] = '/';
                memcpy(candidate + dir_len + 1, prog, prog_len + 1);
            }
        }
        if (candidate == NULL) return ENOMEM;
        execve(candidate, argv, envp);
        int e = errno;
        free(candidate);
        if (e == EACCES) saw_eacces = 1;
        last_errno = e;
        if (colon == NULL) break;
        p = colon + 1;
    }
    return saw_eacces ? EACCES : last_errno;
}

/* Spawns `prog` with argv/envp (owned by the caller).
   flags: bit0 pipe stdin, bit1 pipe stdout, bit2 pipe stderr,
          bit3 inherit stdout, bit4 inherit stderr, bit5 inherit stdin.
   Non-piped, non-inherited streams go to /dev/null.
   cwd == NULL inherits the current directory (posix_spawn);
   otherwise fork + chdir + execve (with a manual PATH search) is used.
   On success in_fd/out_fd/err_fd hold the parent ends (or -1) and
   0 is returned; on failure -2 with *out_errno set. */
static int32_t vael_spawn_core(
    const char *prog, char **argv, char **envp, const char *cwd, int32_t flags,
    int *in_fd, int *out_fd, int *err_fd, pid_t *out_pid, int *out_errno
) {
    *in_fd = -1;
    *out_fd = -1;
    *err_fd = -1;
    *out_pid = -1;
    *out_errno = 0;
    int want_in_pipe = (flags & 1) != 0;
    int want_out_pipe = (flags & 2) != 0 && (flags & 8) == 0;
    int want_err_pipe = (flags & 4) != 0 && (flags & 16) == 0;
    int inherit_in = (flags & 32) != 0;
    int inherit_out = (flags & 8) != 0;
    int inherit_err = (flags & 16) != 0;
    int in_pipe[2] = { -1, -1 };
    int out_pipe[2] = { -1, -1 };
    int err_pipe[2] = { -1, -1 };
    if (want_in_pipe && vael_spawn_make_pipe(in_pipe) != 0) { *out_errno = errno; return -2; }
    if (want_out_pipe && vael_spawn_make_pipe(out_pipe) != 0) {
        *out_errno = errno;
        vael_spawn_close_fd(in_pipe[0]); vael_spawn_close_fd(in_pipe[1]);
        return -2;
    }
    if (want_err_pipe && vael_spawn_make_pipe(err_pipe) != 0) {
        *out_errno = errno;
        vael_spawn_close_fd(in_pipe[0]); vael_spawn_close_fd(in_pipe[1]);
        vael_spawn_close_fd(out_pipe[0]); vael_spawn_close_fd(out_pipe[1]);
        return -2;
    }
    if (cwd == NULL) {
        posix_spawn_file_actions_t fa;
        posix_spawnattr_t attr;
        int null_in = -1, null_out = -1, null_err = -1;
        int rc = posix_spawn_file_actions_init(&fa);
        if (rc != 0) {
            *out_errno = rc;
            vael_spawn_close_fd(in_pipe[0]); vael_spawn_close_fd(in_pipe[1]);
            vael_spawn_close_fd(out_pipe[0]); vael_spawn_close_fd(out_pipe[1]);
            vael_spawn_close_fd(err_pipe[0]); vael_spawn_close_fd(err_pipe[1]);
            return -2;
        }
        if (want_in_pipe) {
            rc = posix_spawn_file_actions_adddup2(&fa, in_pipe[0], 0);
            if (rc == 0) rc = posix_spawn_file_actions_addclose(&fa, in_pipe[0]);
            if (rc == 0) rc = posix_spawn_file_actions_addclose(&fa, in_pipe[1]);
        } else if (!inherit_in) {
            null_in = open("/dev/null", O_RDONLY);
            if (null_in < 0) rc = errno;
            else {
                rc = posix_spawn_file_actions_adddup2(&fa, null_in, 0);
                if (rc == 0) rc = posix_spawn_file_actions_addclose(&fa, null_in);
            }
        }
        if (rc == 0) {
            if (want_out_pipe) {
                rc = posix_spawn_file_actions_adddup2(&fa, out_pipe[1], 1);
                if (rc == 0) rc = posix_spawn_file_actions_addclose(&fa, out_pipe[1]);
                if (rc == 0) rc = posix_spawn_file_actions_addclose(&fa, out_pipe[0]);
            } else if (!inherit_out) {
                null_out = open("/dev/null", O_WRONLY);
                if (null_out < 0) rc = errno;
                else {
                    rc = posix_spawn_file_actions_adddup2(&fa, null_out, 1);
                    if (rc == 0) rc = posix_spawn_file_actions_addclose(&fa, null_out);
                }
            }
        }
        if (rc == 0) {
            if (want_err_pipe) {
                rc = posix_spawn_file_actions_adddup2(&fa, err_pipe[1], 2);
                if (rc == 0) rc = posix_spawn_file_actions_addclose(&fa, err_pipe[1]);
                if (rc == 0) rc = posix_spawn_file_actions_addclose(&fa, err_pipe[0]);
            } else if (!inherit_err) {
                null_err = open("/dev/null", O_WRONLY);
                if (null_err < 0) rc = errno;
                else {
                    rc = posix_spawn_file_actions_adddup2(&fa, null_err, 2);
                    if (rc == 0) rc = posix_spawn_file_actions_addclose(&fa, null_err);
                }
            }
        }
        if (rc != 0) {
            *out_errno = rc;
            posix_spawn_file_actions_destroy(&fa);
            vael_spawn_close_fd(null_in); vael_spawn_close_fd(null_out); vael_spawn_close_fd(null_err);
            vael_spawn_close_fd(in_pipe[0]); vael_spawn_close_fd(in_pipe[1]);
            vael_spawn_close_fd(out_pipe[0]); vael_spawn_close_fd(out_pipe[1]);
            vael_spawn_close_fd(err_pipe[0]); vael_spawn_close_fd(err_pipe[1]);
            return -2;
        }
        (void)posix_spawnattr_init(&attr);
#if defined(POSIX_SPAWN_SETSIGDEF)
        {
            sigset_t def;
            sigemptyset(&def);
            sigaddset(&def, SIGPIPE);
            sigaddset(&def, SIGINT);
            sigaddset(&def, SIGQUIT);
            sigaddset(&def, SIGHUP);
            sigaddset(&def, SIGTERM);
            (void)posix_spawnattr_setsigdefault(&attr, &def);
            (void)posix_spawnattr_setflags(&attr, POSIX_SPAWN_SETSIGDEF);
        }
#endif
        pid_t pid = -1;
        if (vael_spawn_has_slash(prog)) {
            rc = posix_spawn(&pid, prog, &fa, &attr, argv, envp);
        } else {
            rc = posix_spawnp(&pid, prog, &fa, &attr, argv, envp);
        }
        posix_spawnattr_destroy(&attr);
        posix_spawn_file_actions_destroy(&fa);
        vael_spawn_close_fd(null_in); vael_spawn_close_fd(null_out); vael_spawn_close_fd(null_err);
        if (rc != 0) {
            *out_errno = rc;
            vael_spawn_close_fd(in_pipe[0]); vael_spawn_close_fd(in_pipe[1]);
            vael_spawn_close_fd(out_pipe[0]); vael_spawn_close_fd(out_pipe[1]);
            vael_spawn_close_fd(err_pipe[0]); vael_spawn_close_fd(err_pipe[1]);
            return -2;
        }
        /* Parent ends are the opposite sides of each pipe. */
        vael_spawn_close_fd(in_pipe[0]);
        vael_spawn_close_fd(out_pipe[1]);
        vael_spawn_close_fd(err_pipe[1]);
        *in_fd = in_pipe[1];
        *out_fd = out_pipe[0];
        *err_fd = err_pipe[0];
        *out_pid = pid;
        return 0;
    }
    /* cwd requested: fork + chdir + dup2 + exec. The O_CLOEXEC error
       pipe reports a chdir/exec errno to the parent (whose read end
       sees EOF the moment exec succeeds and closes the write end), so
       a spawn failure is not mistaken for a child exiting 127. */
    int exec_err_pipe[2] = { -1, -1 };
    if (vael_spawn_make_pipe(exec_err_pipe) != 0) {
        *out_errno = errno;
        vael_spawn_close_fd(in_pipe[0]); vael_spawn_close_fd(in_pipe[1]);
        vael_spawn_close_fd(out_pipe[0]); vael_spawn_close_fd(out_pipe[1]);
        vael_spawn_close_fd(err_pipe[0]); vael_spawn_close_fd(err_pipe[1]);
        return -2;
    }
    pid_t pid = fork();
    if (pid < 0) {
        *out_errno = errno;
        vael_spawn_close_fd(in_pipe[0]); vael_spawn_close_fd(in_pipe[1]);
        vael_spawn_close_fd(out_pipe[0]); vael_spawn_close_fd(out_pipe[1]);
        vael_spawn_close_fd(err_pipe[0]); vael_spawn_close_fd(err_pipe[1]);
        vael_spawn_close_fd(exec_err_pipe[0]); vael_spawn_close_fd(exec_err_pipe[1]);
        return -2;
    }
    if (pid == 0) {
        signal(SIGPIPE, SIG_DFL);
        signal(SIGINT, SIG_DFL);
        signal(SIGQUIT, SIG_DFL);
        signal(SIGHUP, SIG_DFL);
        signal(SIGTERM, SIG_DFL);
        if (exec_err_pipe[1] >= 0 && exec_err_pipe[1] <= 2) {
            int nf = fcntl(exec_err_pipe[1], F_DUPFD, 3);
            if (nf >= 0) {
                int fl = fcntl(nf, F_GETFD, 0);
                if (fl >= 0) (void)fcntl(nf, F_SETFD, fl | FD_CLOEXEC);
                exec_err_pipe[1] = nf;
            }
        }
        if (exec_err_pipe[0] > 2) close(exec_err_pipe[0]);
        if (chdir(cwd) != 0) {
            int err = errno;
            if (exec_err_pipe[1] >= 0) {
                ssize_t ignored = write(exec_err_pipe[1], &err, sizeof(err));
                (void)ignored;
            }
            _exit(127);
        }
        if (want_in_pipe) {
            if (in_pipe[0] != 0) (void)dup2(in_pipe[0], 0);
        } else if (!inherit_in) {
            int fd = open("/dev/null", O_RDONLY);
            if (fd >= 0) { if (fd != 0) (void)dup2(fd, 0); if (fd > 2) close(fd); }
        }
        if (want_out_pipe) {
            if (out_pipe[1] != 1) (void)dup2(out_pipe[1], 1);
        } else if (!inherit_out) {
            int fd = open("/dev/null", O_WRONLY);
            if (fd >= 0) { if (fd != 1) (void)dup2(fd, 1); if (fd > 2) close(fd); }
        }
        if (want_err_pipe) {
            if (err_pipe[1] != 2) (void)dup2(err_pipe[1], 2);
        } else if (!inherit_err) {
            int fd = open("/dev/null", O_WRONLY);
            if (fd >= 0) { if (fd != 2) (void)dup2(fd, 2); if (fd > 2) close(fd); }
        }
        int all_fds[6] = { in_pipe[0], in_pipe[1], out_pipe[0], out_pipe[1], err_pipe[0], err_pipe[1] };
        for (int i = 0; i < 6; i++) {
            if (all_fds[i] > 2 && all_fds[i] != exec_err_pipe[1]) close(all_fds[i]);
        }
        int exec_errno = vael_spawn_exec_in_child(prog, argv, envp);
        if (exec_err_pipe[1] >= 0) {
            int err = exec_errno != 0 ? exec_errno : ENOENT;
            ssize_t ignored = write(exec_err_pipe[1], &err, sizeof(err));
            (void)ignored;
        }
        _exit(127);
    }
    vael_spawn_close_fd(exec_err_pipe[1]);
    int child_errno = 0;
    size_t got = 0;
    while (got < sizeof(child_errno)) {
        ssize_t r = read(exec_err_pipe[0], (char *)&child_errno + got, sizeof(child_errno) - got);
        if (r > 0) { got += (size_t)r; continue; }
        if (r == 0) break;
        if (errno == EINTR) continue;
        break;
    }
    vael_spawn_close_fd(exec_err_pipe[0]);
    if (got == sizeof(child_errno)) {
        int st = 0;
        pid_t w;
        do { w = waitpid(pid, &st, 0); } while (w < 0 && errno == EINTR);
        (void)w;
        vael_spawn_close_fd(in_pipe[0]); vael_spawn_close_fd(in_pipe[1]);
        vael_spawn_close_fd(out_pipe[0]); vael_spawn_close_fd(out_pipe[1]);
        vael_spawn_close_fd(err_pipe[0]); vael_spawn_close_fd(err_pipe[1]);
        *out_errno = child_errno;
        return -2;
    }
    vael_spawn_close_fd(in_pipe[0]);
    vael_spawn_close_fd(out_pipe[1]);
    vael_spawn_close_fd(err_pipe[1]);
    *in_fd = in_pipe[1];
    *out_fd = out_pipe[0];
    *err_fd = err_pipe[0];
    *out_pid = pid;
    return 0;
}

typedef struct {
    uint64_t id;
    uint8_t *out_data;
    size_t out_len;
    uint8_t *err_data;
    size_t err_len;
} VaelSpawnResultSlot;

static VaelSpawnResultSlot *g_spawn_results = NULL;
static size_t g_spawn_result_cap = 0;
static uint64_t g_next_spawn_result_id = 1;

/* Caller holds lock_store(). Returns the new slot id or 0. */
static uint64_t vael_spawn_result_insert_locked(uint8_t *out_data, size_t out_len, uint8_t *err_data, size_t err_len) {
    size_t idx = g_spawn_result_cap;
    for (size_t i = 0; i < g_spawn_result_cap; i++) {
        if (g_spawn_results[i].id == 0) { idx = i; break; }
    }
    if (idx == g_spawn_result_cap) {
        size_t new_cap = g_spawn_result_cap == 0 ? 16 : g_spawn_result_cap * 2;
        VaelSpawnResultSlot *grown = (VaelSpawnResultSlot *)realloc(g_spawn_results, new_cap * sizeof(VaelSpawnResultSlot));
        if (grown == NULL) return 0;
        memset(grown + g_spawn_result_cap, 0, (new_cap - g_spawn_result_cap) * sizeof(VaelSpawnResultSlot));
        g_spawn_results = grown;
        g_spawn_result_cap = new_cap;
    }
    uint64_t id = g_next_spawn_result_id++;
    if (g_next_spawn_result_id == 0) g_next_spawn_result_id = 1;
    g_spawn_results[idx].id = id;
    g_spawn_results[idx].out_data = out_data;
    g_spawn_results[idx].out_len = out_len;
    g_spawn_results[idx].err_data = err_data;
    g_spawn_results[idx].err_len = err_len;
    return id;
}

typedef struct {
    uint64_t id;
    uint64_t owner_slot;
    pid_t pid;
    int out_fd;
    int err_fd;
    int reaped;
    int status;
} VaelSpawnSlot;

static VaelSpawnSlot *g_spawn_slots = NULL;
static size_t g_spawn_slot_cap = 0;
static uint64_t g_next_spawn_id = 1;

#endif /* !defined(_WIN32) */

int32_t vael_core_spawn_sync(
    const uint8_t *program, size_t program_len,
    const uint8_t *argv_blob, size_t argv_blob_len, int32_t argc,
    const uint8_t *envp_blob, size_t envp_blob_len, int32_t envc,
    const uint8_t *cwd, size_t cwd_len,
    const uint8_t *stdin_data, size_t stdin_len,
    int32_t stdio_flags, int64_t timeout_ms, uint64_t max_buffer,
    uint64_t *out_res_id, int32_t *out_pid, int32_t *out_exit_code,
    int32_t *out_term_sig, int32_t *out_timed_out, int32_t *out_enobufs,
    int32_t *out_errno
) {
    if (out_res_id != NULL) *out_res_id = 0;
    if (out_pid != NULL) *out_pid = -1;
    if (out_exit_code != NULL) *out_exit_code = -1;
    if (out_term_sig != NULL) *out_term_sig = 0;
    if (out_timed_out != NULL) *out_timed_out = 0;
    if (out_enobufs != NULL) *out_enobufs = 0;
    if (out_errno != NULL) *out_errno = 0;
#if defined(_WIN32)
    (void)program; (void)program_len; (void)argv_blob; (void)argv_blob_len; (void)argc;
    (void)envp_blob; (void)envp_blob_len; (void)envc; (void)cwd; (void)cwd_len;
    (void)stdin_data; (void)stdin_len; (void)stdio_flags; (void)timeout_ms; (void)max_buffer;
    return -1;
#else
    if (program == NULL || program_len == 0 || argc < 1) {
        if (out_errno != NULL) *out_errno = EINVAL;
        return -2;
    }
    char *prog_str = vael_spawn_copy_bytes(program, program_len);
    char **argv = NULL;
    char **envp = NULL;
    char *cwd_str = NULL;
    if (prog_str == NULL || vael_spawn_build_vec(argv_blob, argv_blob_len, argc, &argv) != 0) {
        free(prog_str);
        if (out_errno != NULL) *out_errno = ENOMEM;
        return -2;
    }
    if (envc >= 0) {
        if (vael_spawn_build_vec(envp_blob, envp_blob_len, envc, &envp) != 0) {
            free(prog_str);
            vael_spawn_free_vec(argv, argc);
            if (out_errno != NULL) *out_errno = ENOMEM;
            return -2;
        }
    } else {
        envp = environ;
    }
    if (cwd_len > 0) {
        cwd_str = vael_spawn_copy_bytes(cwd, cwd_len);
        if (cwd_str == NULL || cwd_str[0] == '\0') {
            free(cwd_str);
            cwd_str = NULL;
        }
    }
    size_t effective_max = max_buffer == 0 ? (size_t)64 * 1024 * 1024 : (size_t)max_buffer;
    if (effective_max < (size_t)64 * 1024 * 1024 && max_buffer != 0) {
        /* Caller-specified caps below the default are honoured as-is. */
    }
    int in_fd = -1, out_fd = -1, err_fd = -1;
    pid_t pid = -1;
    int spawn_errno = 0;
    int32_t src = vael_spawn_core(prog_str, argv, envp, cwd_str, stdio_flags, &in_fd, &out_fd, &err_fd, &pid, &spawn_errno);
    free(prog_str);
    vael_spawn_free_vec(argv, argc);
    if (envc >= 0) vael_spawn_free_vec(envp, envc);
    free(cwd_str);
    if (src != 0) {
        if (out_errno != NULL) *out_errno = spawn_errno != 0 ? spawn_errno : ENOENT;
        return -2;
    }
    vael_spawn_ensure_sigpipe_ignored();
    vael_spawn_set_nonblock(in_fd);
    vael_spawn_set_nonblock(out_fd);
    vael_spawn_set_nonblock(err_fd);
    VaelSpawnDyn out_dyn;
    VaelSpawnDyn err_dyn;
    out_dyn.data = NULL; out_dyn.len = 0; out_dyn.cap = 0;
    err_dyn.data = NULL; err_dyn.len = 0; err_dyn.cap = 0;
    int timed_out = 0;
    int enobufs = 0;
    int kill_sent = 0;
    int term_sent = 0;
    int64_t start_ms = vael_spawn_now_ms();
    int64_t deadline_ms = timeout_ms > 0 ? start_ms + timeout_ms : 0;
    int64_t term_deadline_ms = 0;
    size_t stdin_off = 0;
    if (in_fd >= 0 && (stdin_len == 0 || stdin_data == NULL)) {
        close(in_fd);
        in_fd = -1;
    }
    int reaped = 0;
    int status = 0;
    uint8_t tmp[16384];
    while (!reaped || out_fd >= 0 || err_fd >= 0) {
        int64_t now_ms = vael_spawn_now_ms();
        if (timeout_ms > 0 && !timed_out && now_ms >= deadline_ms) {
            timed_out = 1;
            if (kill(pid, SIGTERM) == 0) {
                term_sent = 1;
                term_deadline_ms = now_ms + 50;
            } else {
                term_sent = 1;
                term_deadline_ms = now_ms;
            }
        }
        if (timed_out && term_sent && !kill_sent && now_ms >= term_deadline_ms) {
            kill(pid, SIGKILL);
            kill_sent = 1;
        }
        if (!reaped) {
            pid_t w;
            do { w = waitpid(pid, &status, WNOHANG); } while (w < 0 && errno == EINTR);
            if (w == pid) reaped = 1;
            else if (w < 0 && errno == ECHILD) { reaped = 1; status = 0; }
        }
        if (reaped && out_fd < 0 && err_fd < 0) break;
        struct pollfd pfds[3];
        int in_idx = -1, out_idx = -1, err_idx = -1;
        int nfds = 0;
        if (in_fd >= 0) {
            pfds[nfds].fd = in_fd;
            pfds[nfds].events = POLLOUT;
            pfds[nfds].revents = 0;
            in_idx = nfds++;
        }
        if (out_fd >= 0) {
            pfds[nfds].fd = out_fd;
            pfds[nfds].events = POLLIN;
            pfds[nfds].revents = 0;
            out_idx = nfds++;
        }
        if (err_fd >= 0) {
            pfds[nfds].fd = err_fd;
            pfds[nfds].events = POLLIN;
            pfds[nfds].revents = 0;
            err_idx = nfds++;
        }
        int poll_timeout = 50;
        if (timed_out && !kill_sent) {
            int64_t rem = term_deadline_ms - now_ms;
            poll_timeout = rem < 0 ? 0 : (rem > 50 ? 50 : (int)rem);
        } else if (timeout_ms > 0 && !timed_out) {
            int64_t rem = deadline_ms - now_ms;
            poll_timeout = rem < 0 ? 0 : (rem > 50 ? 50 : (int)rem);
        }
        if (nfds > 0) {
            int pr;
            do { pr = poll(pfds, nfds, poll_timeout); } while (pr < 0 && errno == EINTR);
            (void)pr;
        } else {
            struct timespec ts;
            ts.tv_sec = 0;
            ts.tv_nsec = 1000000L;
            nanosleep(&ts, NULL);
        }
        if (in_fd >= 0 && stdin_off >= stdin_len) {
            close(in_fd);
            in_fd = -1;
        } else if (in_fd >= 0 && in_idx >= 0 && (pfds[in_idx].revents & (POLLOUT | POLLERR | POLLHUP)) != 0) {
            ssize_t wr = write(in_fd, stdin_data + stdin_off, stdin_len - stdin_off);
            if (wr > 0) {
                stdin_off += (size_t)wr;
            } else if (wr < 0 && errno != EINTR && errno != EAGAIN && errno != EWOULDBLOCK) {
                close(in_fd);
                in_fd = -1;
            }
            if (in_fd >= 0 && stdin_off >= stdin_len) {
                close(in_fd);
                in_fd = -1;
            }
        }
        if (out_fd >= 0 && out_idx >= 0 && (pfds[out_idx].revents & (POLLIN | POLLHUP | POLLERR)) != 0) {
            for (;;) {
                ssize_t r = read(out_fd, tmp, sizeof(tmp));
                if (r > 0) {
                    if (!enobufs) {
                        if (vael_spawn_dyn_append_upto(&out_dyn, tmp, (size_t)r, effective_max + 1) != 0) {
                            enobufs = 1;
                        }
                        if (out_dyn.len > effective_max) enobufs = 1;
                        if (enobufs) {
                            kill(pid, SIGKILL);
                            kill_sent = 1;
                        }
                    }
                    continue;
                }
                if (r == 0) {
                    close(out_fd);
                    out_fd = -1;
                    break;
                }
                if (errno == EINTR) continue;
                if (errno == EAGAIN || errno == EWOULDBLOCK) break;
                close(out_fd);
                out_fd = -1;
                break;
            }
        }
        if (err_fd >= 0 && err_idx >= 0 && (pfds[err_idx].revents & (POLLIN | POLLHUP | POLLERR)) != 0) {
            for (;;) {
                ssize_t r = read(err_fd, tmp, sizeof(tmp));
                if (r > 0) {
                    if (!enobufs) {
                        if (vael_spawn_dyn_append_upto(&err_dyn, tmp, (size_t)r, effective_max + 1) != 0) {
                            enobufs = 1;
                        }
                        if (err_dyn.len > effective_max) enobufs = 1;
                        if (enobufs) {
                            kill(pid, SIGKILL);
                            kill_sent = 1;
                        }
                    }
                    continue;
                }
                if (r == 0) {
                    close(err_fd);
                    err_fd = -1;
                    break;
                }
                if (errno == EINTR) continue;
                if (errno == EAGAIN || errno == EWOULDBLOCK) break;
                close(err_fd);
                err_fd = -1;
                break;
            }
        }
    }
    if (!reaped) {
        pid_t w;
        do { w = waitpid(pid, &status, 0); } while (w < 0 && errno == EINTR);
        (void)w;
    }
    if (in_fd >= 0) close(in_fd);
    if (out_fd >= 0) close(out_fd);
    if (err_fd >= 0) close(err_fd);
    if (out_dyn.data == NULL) {
        out_dyn.data = (uint8_t *)malloc(1);
        out_dyn.len = 0;
    }
    if (err_dyn.data == NULL) {
        err_dyn.data = (uint8_t *)malloc(1);
        err_dyn.len = 0;
    }
    lock_store();
    uint64_t res_id = vael_spawn_result_insert_locked(out_dyn.data, out_dyn.len, err_dyn.data, err_dyn.len);
    unlock_store();
    if (res_id == 0) {
        vael_secure_zero(out_dyn.data, out_dyn.len);
        vael_secure_zero(err_dyn.data, err_dyn.len);
        free(out_dyn.data);
        free(err_dyn.data);
        if (out_errno != NULL) *out_errno = ENOMEM;
        if (out_pid != NULL) *out_pid = (int32_t)pid;
        return -2;
    }
    if (out_res_id != NULL) *out_res_id = res_id;
    if (out_pid != NULL) *out_pid = (int32_t)pid;
    if (out_exit_code != NULL) *out_exit_code = WIFEXITED(status) ? WEXITSTATUS(status) : -1;
    if (out_term_sig != NULL) *out_term_sig = WIFSIGNALED(status) ? WTERMSIG(status) : 0;
    if (out_timed_out != NULL) *out_timed_out = timed_out;
    if (out_enobufs != NULL) *out_enobufs = enobufs;
    if (out_errno != NULL) *out_errno = 0;
    return 0;
#endif
}

int32_t vael_core_spawn_result_lens(uint64_t res_id, size_t *out_len, size_t *err_len) {
#if defined(_WIN32)
    (void)res_id; (void)out_len; (void)err_len;
    return -1;
#else
    if (res_id == 0) return -1;
    lock_store();
    for (size_t i = 0; i < g_spawn_result_cap; i++) {
        if (g_spawn_results[i].id == res_id) {
            if (out_len != NULL) *out_len = g_spawn_results[i].out_len;
            if (err_len != NULL) *err_len = g_spawn_results[i].err_len;
            unlock_store();
            return 0;
        }
    }
    unlock_store();
    return -1;
#endif
}

int32_t vael_core_spawn_result_copy(uint64_t res_id, uint8_t *out_buf, size_t out_cap, uint8_t *err_buf, size_t err_cap) {
#if defined(_WIN32)
    (void)res_id; (void)out_buf; (void)out_cap; (void)err_buf; (void)err_cap;
    return -1;
#else
    if (res_id == 0) return -1;
    lock_store();
    for (size_t i = 0; i < g_spawn_result_cap; i++) {
        if (g_spawn_results[i].id == res_id) {
            size_t oc = g_spawn_results[i].out_len < out_cap ? g_spawn_results[i].out_len : out_cap;
            size_t ec = g_spawn_results[i].err_len < err_cap ? g_spawn_results[i].err_len : err_cap;
            if (oc > 0 && out_buf != NULL && g_spawn_results[i].out_data != NULL) memcpy(out_buf, g_spawn_results[i].out_data, oc);
            if (ec > 0 && err_buf != NULL && g_spawn_results[i].err_data != NULL) memcpy(err_buf, g_spawn_results[i].err_data, ec);
            unlock_store();
            return 0;
        }
    }
    unlock_store();
    return -1;
#endif
}

int32_t vael_core_spawn_result_free(uint64_t res_id) {
#if defined(_WIN32)
    (void)res_id;
    return -1;
#else
    if (res_id == 0) return -1;
    lock_store();
    for (size_t i = 0; i < g_spawn_result_cap; i++) {
        if (g_spawn_results[i].id == res_id) {
            vael_secure_zero(g_spawn_results[i].out_data, g_spawn_results[i].out_len);
            vael_secure_zero(g_spawn_results[i].err_data, g_spawn_results[i].err_len);
            free(g_spawn_results[i].out_data);
            free(g_spawn_results[i].err_data);
            g_spawn_results[i].out_data = NULL;
            g_spawn_results[i].err_data = NULL;
            g_spawn_results[i].out_len = 0;
            g_spawn_results[i].err_len = 0;
            g_spawn_results[i].id = 0;
            unlock_store();
            return 0;
        }
    }
    unlock_store();
    return -1;
#endif
}

uint64_t vael_core_spawn_start(
    uint64_t owner_slot,
    const uint8_t *program, size_t program_len,
    const uint8_t *argv_blob, size_t argv_blob_len, int32_t argc,
    const uint8_t *envp_blob, size_t envp_blob_len, int32_t envc,
    const uint8_t *cwd, size_t cwd_len,
    int32_t stdio_flags, int32_t *out_pid, int32_t *out_errno
) {
    if (out_pid != NULL) *out_pid = -1;
    if (out_errno != NULL) *out_errno = 0;
#if defined(_WIN32)
    (void)owner_slot; (void)program; (void)program_len; (void)argv_blob; (void)argv_blob_len;
    (void)argc; (void)envp_blob; (void)envp_blob_len; (void)envc; (void)cwd; (void)cwd_len;
    (void)stdio_flags;
    if (out_errno != NULL) *out_errno = -1;
    return 0;
#else
    if (owner_slot == 0 || program == NULL || program_len == 0 || argc < 1) {
        if (out_errno != NULL) *out_errno = EINVAL;
        return 0;
    }
    char *prog_str = vael_spawn_copy_bytes(program, program_len);
    char **argv = NULL;
    char **envp = NULL;
    char *cwd_str = NULL;
    if (prog_str == NULL || vael_spawn_build_vec(argv_blob, argv_blob_len, argc, &argv) != 0) {
        free(prog_str);
        if (out_errno != NULL) *out_errno = ENOMEM;
        return 0;
    }
    if (envc >= 0) {
        if (vael_spawn_build_vec(envp_blob, envp_blob_len, envc, &envp) != 0) {
            free(prog_str);
            vael_spawn_free_vec(argv, argc);
            if (out_errno != NULL) *out_errno = ENOMEM;
            return 0;
        }
    } else {
        envp = environ;
    }
    if (cwd_len > 0) {
        cwd_str = vael_spawn_copy_bytes(cwd, cwd_len);
        if (cwd_str == NULL || cwd_str[0] == '\0') {
            free(cwd_str);
            cwd_str = NULL;
        }
    }
    int in_fd = -1, out_fd = -1, err_fd = -1;
    pid_t pid = -1;
    int spawn_errno = 0;
    int32_t src = vael_spawn_core(prog_str, argv, envp, cwd_str, stdio_flags, &in_fd, &out_fd, &err_fd, &pid, &spawn_errno);
    free(prog_str);
    vael_spawn_free_vec(argv, argc);
    if (envc >= 0) vael_spawn_free_vec(envp, envc);
    free(cwd_str);
    if (src != 0) {
        if (out_errno != NULL) *out_errno = spawn_errno != 0 ? spawn_errno : ENOENT;
        return 0;
    }
    /* The async handle has no stdin-write operation: close the write
       end so a piped-stdin child observes EOF instead of hanging. */
    if (in_fd >= 0) close(in_fd);
    vael_spawn_set_nonblock(out_fd);
    vael_spawn_set_nonblock(err_fd);
    lock_store();
    size_t idx = g_spawn_slot_cap;
    for (size_t i = 0; i < g_spawn_slot_cap; i++) {
        if (g_spawn_slots[i].id == 0) { idx = i; break; }
    }
    if (idx == g_spawn_slot_cap) {
        size_t new_cap = g_spawn_slot_cap == 0 ? 16 : g_spawn_slot_cap * 2;
        VaelSpawnSlot *grown = (VaelSpawnSlot *)realloc(g_spawn_slots, new_cap * sizeof(VaelSpawnSlot));
        if (grown == NULL) {
            unlock_store();
            if (out_fd >= 0) close(out_fd);
            if (err_fd >= 0) close(err_fd);
            kill(pid, SIGKILL);
            int st;
            pid_t w;
            do { w = waitpid(pid, &st, 0); } while (w < 0 && errno == EINTR);
            if (out_errno != NULL) *out_errno = ENOMEM;
            return 0;
        }
        memset(grown + g_spawn_slot_cap, 0, (new_cap - g_spawn_slot_cap) * sizeof(VaelSpawnSlot));
        g_spawn_slots = grown;
        g_spawn_slot_cap = new_cap;
    }
    uint64_t id = g_next_spawn_id++;
    if (g_next_spawn_id == 0) g_next_spawn_id = 1;
    g_spawn_slots[idx].id = id;
    g_spawn_slots[idx].owner_slot = owner_slot;
    g_spawn_slots[idx].pid = pid;
    g_spawn_slots[idx].out_fd = out_fd;
    g_spawn_slots[idx].err_fd = err_fd;
    g_spawn_slots[idx].reaped = 0;
    g_spawn_slots[idx].status = 0;
    unlock_store();
    if (out_pid != NULL) *out_pid = (int32_t)pid;
    return id;
#endif
}

#if !defined(_WIN32)
static void vael_spawn_drain_fd(int fd, uint8_t *dst, size_t cap, size_t *len_io, int *fd_io) {
    if (fd < 0 || *fd_io < 0) return;
    while (dst != NULL && *len_io < cap) {
        ssize_t r = read(*fd_io, dst + *len_io, cap - *len_io);
        if (r > 0) {
            *len_io += (size_t)r;
            continue;
        }
        if (r == 0) {
            close(*fd_io);
            *fd_io = -1;
            return;
        }
        if (errno == EINTR) continue;
        if (errno == EAGAIN || errno == EWOULDBLOCK) return;
        close(*fd_io);
        *fd_io = -1;
        return;
    }
}
#endif

int32_t vael_core_spawn_poll(
    uint64_t owner_slot, uint64_t id,
    uint8_t *out_buf, size_t out_cap,
    uint8_t *err_buf, size_t err_cap, size_t *out_len, size_t *err_len,
    int32_t *out_exited, int32_t *out_code, int32_t *out_sig
) {
    if (out_len != NULL) *out_len = 0;
    if (err_len != NULL) *err_len = 0;
    if (out_exited != NULL) *out_exited = 0;
    if (out_code != NULL) *out_code = -1;
    if (out_sig != NULL) *out_sig = 0;
#if defined(_WIN32)
    (void)owner_slot; (void)id; (void)out_buf; (void)out_cap; (void)err_buf; (void)err_cap;
    return -1;
#else
    if (owner_slot == 0 || id == 0) return -1;
    lock_store();
    VaelSpawnSlot *slot = NULL;
    for (size_t i = 0; i < g_spawn_slot_cap; i++) {
        if (g_spawn_slots[i].id == id && g_spawn_slots[i].owner_slot == owner_slot) {
            slot = &g_spawn_slots[i];
            break;
        }
    }
    if (slot == NULL) {
        unlock_store();
        return -1;
    }
    size_t olen = 0;
    size_t elen = 0;
    vael_spawn_drain_fd(slot->out_fd, out_buf, out_cap, &olen, &slot->out_fd);
    vael_spawn_drain_fd(slot->err_fd, err_buf, err_cap, &elen, &slot->err_fd);
    if (!slot->reaped) {
        int st = 0;
        pid_t w;
        do { w = waitpid(slot->pid, &st, WNOHANG); } while (w < 0 && errno == EINTR);
        if (w == slot->pid) {
            slot->reaped = 1;
            slot->status = st;
        } else if (w < 0 && errno == ECHILD) {
            slot->reaped = 1;
            slot->status = 0;
        }
    }
    if (out_len != NULL) *out_len = olen;
    if (err_len != NULL) *err_len = elen;
    if (slot->reaped && slot->out_fd < 0 && slot->err_fd < 0) {
        if (out_exited != NULL) *out_exited = 1;
        if (out_code != NULL) *out_code = WIFEXITED(slot->status) ? WEXITSTATUS(slot->status) : -1;
        if (out_sig != NULL) *out_sig = WIFSIGNALED(slot->status) ? WTERMSIG(slot->status) : 0;
    }
    unlock_store();
    return 0;
#endif
}

int32_t vael_core_spawn_kill(uint64_t owner_slot, uint64_t id, int32_t sig) {
#if defined(_WIN32)
    (void)owner_slot; (void)id; (void)sig;
    return -1;
#else
    if (owner_slot == 0 || id == 0 || sig < 0) return -1;
    lock_store();
    pid_t pid = -1;
    int reaped = 0;
    for (size_t i = 0; i < g_spawn_slot_cap; i++) {
        if (g_spawn_slots[i].id == id && g_spawn_slots[i].owner_slot == owner_slot) {
            pid = g_spawn_slots[i].pid;
            reaped = g_spawn_slots[i].reaped;
            break;
        }
    }
    unlock_store();
    if (reaped) return 0;
    if (pid <= 0) return -1;
    return kill(pid, sig) == 0 ? 0 : -1;
#endif
}

int32_t vael_core_spawn_close(uint64_t owner_slot, uint64_t id) {
#if defined(_WIN32)
    (void)owner_slot; (void)id;
    return -1;
#else
    if (owner_slot == 0 || id == 0) return -1;
    pid_t pid = -1;
    int out_fd = -1, err_fd = -1, reaped = 0;
    lock_store();
    int found = 0;
    for (size_t i = 0; i < g_spawn_slot_cap; i++) {
        if (g_spawn_slots[i].id == id && g_spawn_slots[i].owner_slot == owner_slot) {
            pid = g_spawn_slots[i].pid;
            out_fd = g_spawn_slots[i].out_fd;
            err_fd = g_spawn_slots[i].err_fd;
            reaped = g_spawn_slots[i].reaped;
            g_spawn_slots[i].id = 0;
            g_spawn_slots[i].owner_slot = 0;
            g_spawn_slots[i].pid = -1;
            g_spawn_slots[i].out_fd = -1;
            g_spawn_slots[i].err_fd = -1;
            g_spawn_slots[i].reaped = 0;
            g_spawn_slots[i].status = 0;
            found = 1;
            break;
        }
    }
    unlock_store();
    if (!found) return -1;
    if (out_fd >= 0) close(out_fd);
    if (err_fd >= 0) close(err_fd);
    if (!reaped && pid > 0) {
        int st = 0;
        pid_t w;
        do { w = waitpid(pid, &st, WNOHANG); } while (w < 0 && errno == EINTR);
        if (w == 0) {
            /* Still running: closing abandons the slot, so terminate the
               child and reap it (bounded poll, then a blocking wait after
               SIGKILL) instead of leaking a live child / zombie whose
               slot can no longer be found. */
            kill(pid, SIGKILL);
            for (int attempt = 0; attempt < 100 && w == 0; attempt++) {
                struct timespec ts;
                ts.tv_sec = 0;
                ts.tv_nsec = 1000000L;
                nanosleep(&ts, NULL);
                do { w = waitpid(pid, &st, WNOHANG); } while (w < 0 && errno == EINTR);
            }
            if (w == 0) {
                do { w = waitpid(pid, &st, 0); } while (w < 0 && errno == EINTR);
            }
        }
        (void)w;
    }
    return 0;
#endif
}

int32_t vael_core_spawn_cleanup_slot(uint64_t owner_slot) {
#if defined(_WIN32)
    (void)owner_slot;
    return -1;
#else
    if (owner_slot == 0) return -1;
    /* Collect first (bounded by the slot table), then release outside
       the lock so a brief reap poll cannot stall other owners. */
    size_t count = 0;
    lock_store();
    for (size_t i = 0; i < g_spawn_slot_cap; i++) {
        if (g_spawn_slots[i].id != 0 && g_spawn_slots[i].owner_slot == owner_slot) count++;
    }
    if (count == 0) {
        unlock_store();
        return 0;
    }
    pid_t *pids = (pid_t *)malloc(count * sizeof(pid_t));
    int *fds = (int *)malloc(count * 2 * sizeof(int));
    int *states = (int *)malloc(count * sizeof(int));
    if (pids == NULL || fds == NULL || states == NULL) {
        free(pids); free(fds); free(states);
        unlock_store();
        return -1;
    }
    size_t n = 0;
    for (size_t i = 0; i < g_spawn_slot_cap; i++) {
        if (g_spawn_slots[i].id != 0 && g_spawn_slots[i].owner_slot == owner_slot) {
            pids[n] = g_spawn_slots[i].pid;
            fds[n * 2] = g_spawn_slots[i].out_fd;
            fds[n * 2 + 1] = g_spawn_slots[i].err_fd;
            states[n] = g_spawn_slots[i].reaped;
            g_spawn_slots[i].id = 0;
            g_spawn_slots[i].owner_slot = 0;
            g_spawn_slots[i].pid = -1;
            g_spawn_slots[i].out_fd = -1;
            g_spawn_slots[i].err_fd = -1;
            g_spawn_slots[i].reaped = 0;
            g_spawn_slots[i].status = 0;
            n++;
        }
    }
    unlock_store();
    for (size_t i = 0; i < n; i++) {
        if (fds[i * 2] >= 0) close(fds[i * 2]);
        if (fds[i * 2 + 1] >= 0) close(fds[i * 2 + 1]);
        if (!states[i] && pids[i] > 0) {
            kill(pids[i], SIGKILL);
            int st = 0;
            for (int attempt = 0; attempt < 100; attempt++) {
                pid_t w;
                do { w = waitpid(pids[i], &st, WNOHANG); } while (w < 0 && errno == EINTR);
                if (w == pids[i] || (w < 0 && errno == ECHILD)) break;
                struct timespec ts;
                ts.tv_sec = 0;
                ts.tv_nsec = 1000000L;
                nanosleep(&ts, NULL);
            }
        }
    }
    free(pids);
    free(fds);
    free(states);
    return 0;
#endif
}
