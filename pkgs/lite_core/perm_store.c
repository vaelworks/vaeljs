#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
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
    uint8_t *data;
    size_t len;
} PermSlot;

static PermSlot *g_slots = NULL;
static size_t g_cap = 0;
static uint64_t g_next_id = 1;


/* Optional runtime-loaded libzstd: the host ops for node:zlib zstd use
   these shims so no link-time dependency is introduced. When libzstd is
   unavailable every entry point reports failure and callers fall back to
   the pure-JS raw-block codec. */
typedef size_t (*VaelZstdDecompressFn)(void *, size_t, const void *, size_t);
typedef size_t (*VaelZstdCompressFn)(void *, size_t, const void *, size_t);
typedef unsigned (*VaelZstdIsErrorFn)(size_t);
typedef unsigned long long (*VaelZstdFrameSizeFn)(const void *, size_t);
typedef size_t (*VaelZstdBoundFn)(size_t);

#if defined(_WIN32)
static void *vael_zstd_handle(void) {
    static void *h = NULL;
    static int tried = 0;
    if (!tried) {
        tried = 1;
        h = (void *)LoadLibraryA("zstd.dll");
    }
    return h;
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
}
static void *vael_zstd_handle(void) {
    pthread_once(&vael_zstd_once, vael_zstd_init_lib);
    return vael_zstd_lib_handle;
}
#endif

static void *vael_zstd_sym(const char *name) {
    void *h = vael_zstd_handle();
    if (h == NULL) return NULL;
#if defined(_WIN32)
    return (void *)GetProcAddress((HMODULE)h, name);
#else
    return dlsym(h, name);
#endif
}

int32_t vael_lite_zstd_decompress(const uint8_t *src, size_t src_len, uint8_t *dst, size_t dst_cap, size_t *out_len) {
    VaelZstdDecompressFn fn = (VaelZstdDecompressFn)vael_zstd_sym("ZSTD_decompress");
    VaelZstdIsErrorFn is_error = (VaelZstdIsErrorFn)vael_zstd_sym("ZSTD_isError");
    if (fn == NULL || is_error == NULL) return -1;
    size_t ret = fn(dst, dst_cap, src, src_len);
    if (is_error(ret)) return -2;
    if (ret > dst_cap) return -2;
    if (out_len != NULL) *out_len = ret;
    return 0;
}

int32_t vael_lite_zstd_compress(const uint8_t *src, size_t src_len, uint8_t *dst, size_t dst_cap, size_t *out_len) {
    VaelZstdCompressFn fn = (VaelZstdCompressFn)vael_zstd_sym("ZSTD_compress");
    VaelZstdIsErrorFn is_error = (VaelZstdIsErrorFn)vael_zstd_sym("ZSTD_isError");
    if (fn == NULL || is_error == NULL) return -1;
    size_t ret = fn(dst, dst_cap, src, src_len);
    if (is_error(ret)) return -1;
    if (ret > dst_cap) return -2;
    if (out_len != NULL) *out_len = ret;
    return 0;
}

int64_t vael_lite_zstd_frame_size(const uint8_t *src, size_t src_len) {
    VaelZstdFrameSizeFn fn = (VaelZstdFrameSizeFn)vael_zstd_sym("ZSTD_getFrameContentSize");
    if (fn == NULL) return -1;
    unsigned long long v = fn(src, src_len);
    if (v == (unsigned long long)-1) return -1;
    if (v == (unsigned long long)-2) return -3;
    if (v > 134217728ull) return -3;
    return (int64_t)v;
}

uint64_t vael_lite_zstd_bound(size_t src_len) {
    VaelZstdBoundFn fn = (VaelZstdBoundFn)vael_zstd_sym("ZSTD_compressBound");
    if (fn == NULL) return 0;
    return (uint64_t)fn(src_len);
}

uint64_t vael_lite_perm_store_insert(const uint8_t *json, size_t len) {
    uint8_t *copy = (uint8_t *)malloc(len > 0 ? len : 1);
    if (copy == NULL) {
        return 0;
    }
    if (len > 0 && json != NULL) {
        memcpy(copy, json, len);
    }

    lock_store();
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
            unlock_store();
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
    g_slots[idx].id = id;
    g_slots[idx].data = copy;
    g_slots[idx].len = len;
    unlock_store();
    return id;
}

int32_t vael_lite_perm_store_get(uint64_t slot_id, uint8_t *out, size_t cap, size_t *out_len) {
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

void vael_lite_perm_store_remove(uint64_t slot_id) {
    if (slot_id == 0) {
        return;
    }
    uint8_t *to_free = NULL;
    lock_store();
    for (size_t i = 0; i < g_cap; i++) {
        if (g_slots[i].id == slot_id) {
            to_free = g_slots[i].data;
            g_slots[i].id = 0;
            g_slots[i].data = NULL;
            g_slots[i].len = 0;
            break;
        }
    }
    unlock_store();
    free(to_free);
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

uint64_t vael_lite_udp_insert(uint64_t owner_slot, int32_t fd, uint16_t port, uint8_t is_ipv6) {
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

int32_t vael_lite_udp_get(uint64_t owner_slot, uint64_t id, int32_t *out_fd, uint16_t *out_port, uint8_t *out_is_ipv6) {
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

int32_t vael_lite_udp_remove(uint64_t owner_slot, uint64_t id, int32_t *out_fd, uint16_t *out_port, uint8_t *out_is_ipv6) {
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

int32_t vael_lite_udp_pop_for_slot(uint64_t owner_slot, int32_t *out_fd, uint16_t *out_port, uint8_t *out_is_ipv6) {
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

void vael_lite_udp_close_fd(int32_t fd) {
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

uint64_t vael_lite_tcp_listener_insert(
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

int32_t vael_lite_tcp_listener_get(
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

int32_t vael_lite_tcp_listener_remove(uint64_t owner_slot, uint64_t id, int32_t *out_fd, uint16_t *out_port) {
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

int32_t vael_lite_tcp_listener_pop_for_slot(uint64_t owner_slot, int32_t *out_fd, uint16_t *out_port) {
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

uint64_t vael_lite_tcp_conn_insert(uint64_t owner_slot, int32_t fd) {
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

int32_t vael_lite_tcp_conn_remove(uint64_t owner_slot, uint64_t id, int32_t *out_fd) {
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

int32_t vael_lite_tcp_conn_pop_for_slot(uint64_t owner_slot, int32_t *out_fd) {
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

uint64_t vael_lite_tcp_client_insert(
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

int32_t vael_lite_tcp_client_get(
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

int32_t vael_lite_tcp_client_remove(uint64_t owner_slot, uint64_t id, int32_t *out_fd) {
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

int32_t vael_lite_tcp_client_pop_for_slot(uint64_t owner_slot, int32_t *out_fd) {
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
