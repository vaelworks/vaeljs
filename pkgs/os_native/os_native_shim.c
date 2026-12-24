/* Cross-platform zero-dependency OS, TTY, and DNS shim for vaeljs.os_native. */
#ifndef _WIN32
#define _POSIX_C_SOURCE 200112L
#endif

#ifdef __APPLE__
#ifndef _DARWIN_C_SOURCE
#define _DARWIN_C_SOURCE
#endif
#endif

#include <stddef.h>
#include <stdint.h>
#include <string.h>

#ifdef _WIN32
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <winsock2.h>
#include <ws2tcpip.h>
#include <windows.h>
#include <io.h>
#else
#include <arpa/inet.h>
#include <netdb.h>
#include <netinet/in.h>
#include <sys/socket.h>
#include <sys/types.h>
#include <unistd.h>
#endif

static void write_buf(
    const char *src,
    size_t src_len,
    uint8_t *buf,
    size_t cap,
    size_t *out_len
) {
    if (out_len) *out_len = 0;
    if (!src || !buf || cap == 0 || src_len == 0) return;
    size_t copy = src_len < cap ? src_len : cap;
    memcpy(buf, src, copy);
    if (out_len) *out_len = copy;
}

static void write_cstr(
    const char *msg,
    uint8_t *buf,
    size_t cap,
    size_t *out_len
) {
    if (!msg) msg = "unknown error";
    write_buf(msg, strlen(msg), buf, cap, out_len);
}

int32_t vael_os_isatty(int32_t fd) {
    if (fd < 0) return 0;
#ifdef _WIN32
    return _isatty(fd) ? 1 : 0;
#else
    return isatty(fd) ? 1 : 0;
#endif
}

int32_t vael_os_hostname(uint8_t *out_buf, size_t out_cap, size_t *out_len) {
    if (out_len) *out_len = 0;
#ifdef _WIN32
    char buf[MAX_COMPUTERNAME_LENGTH + 1];
    DWORD sz = (DWORD)sizeof(buf);
    if (!GetComputerNameA(buf, &sz)) {
        return -1;
    }
    buf[sizeof(buf) - 1] = '\0';
    write_buf(buf, (size_t)sz, out_buf, out_cap, out_len);
    return 0;
#else
    char buf[256];
    if (gethostname(buf, sizeof(buf)) != 0) {
        return -1;
    }
    buf[sizeof(buf) - 1] = '\0';
    write_cstr(buf, out_buf, out_cap, out_len);
    return 0;
#endif
}

uint32_t vael_os_cpu_count(void) {
#ifdef _WIN32
    SYSTEM_INFO si;
    GetSystemInfo(&si);
    return (si.dwNumberOfProcessors >= 1) ? (uint32_t)si.dwNumberOfProcessors : 1u;
#else
    long n = sysconf(_SC_NPROCESSORS_ONLN);
    return (n >= 1) ? (uint32_t)n : 1u;
#endif
}

#ifdef _WIN32
static INIT_ONCE vael_wsa_once = INIT_ONCE_STATIC_INIT;

static BOOL CALLBACK vael_init_wsa_cb(PINIT_ONCE once, PVOID param, PVOID *ctx) {
    (void)once;
    (void)param;
    (void)ctx;
    WSADATA wsa;
    return WSAStartup(MAKEWORD(2, 2), &wsa) == 0 ? TRUE : FALSE;
}
#endif

int32_t vael_os_dns_lookup(
    const uint8_t *host,
    size_t host_len,
    uint8_t *out_addr,
    size_t out_cap,
    size_t *out_len,
    uint8_t *out_family,
    uint8_t *err_buf,
    size_t err_cap,
    size_t *err_len
) {
    if (out_len) *out_len = 0;
    if (out_family) *out_family = 0;
    if (err_len) *err_len = 0;

    if (!host || host_len == 0 || host_len > 253 || memchr(host, '\0', host_len) != NULL) {
        write_cstr("invalid hostname", err_buf, err_cap, err_len);
        return -1;
    }

    char chost[256];
    memcpy(chost, host, host_len);
    chost[host_len] = '\0';

#ifdef _WIN32
    if (!InitOnceExecuteOnce(&vael_wsa_once, vael_init_wsa_cb, NULL, NULL)) {
        write_cstr("WSAStartup failed", err_buf, err_cap, err_len);
        return -1;
    }
#endif

    struct addrinfo hints;
    memset(&hints, 0, sizeof(hints));
    hints.ai_family = AF_UNSPEC;
    hints.ai_socktype = SOCK_STREAM;

    struct addrinfo *res = NULL;
    int rc = getaddrinfo(chost, NULL, &hints, &res);
    if (rc != 0) {
#ifdef _WIN32
        char msg_buf[256];
        DWORD n = FormatMessageA(
            FORMAT_MESSAGE_FROM_SYSTEM | FORMAT_MESSAGE_IGNORE_INSERTS,
            NULL,
            (DWORD)rc,
            0,
            msg_buf,
            (DWORD)sizeof(msg_buf),
            NULL
        );
        while (n > 0 && (msg_buf[n - 1] == '\r' || msg_buf[n - 1] == '\n' || msg_buf[n - 1] == ' ')) {
            n--;
        }
        if (n > 0) {
            write_buf(msg_buf, (size_t)n, err_buf, err_cap, err_len);
        } else {
            write_cstr("getaddrinfo failed", err_buf, err_cap, err_len);
        }
#else
        const char *msg = gai_strerror(rc);
        write_cstr(msg ? msg : "getaddrinfo failed", err_buf, err_cap, err_len);
#endif
        return -1;
    }

    for (struct addrinfo *p = res; p != NULL; p = p->ai_next) {
        if (!p->ai_addr) continue;
        char addr_str[INET6_ADDRSTRLEN];
        if (p->ai_family == AF_INET && (size_t)p->ai_addrlen >= sizeof(struct sockaddr_in)) {
            const struct sockaddr_in *sin = (const struct sockaddr_in *)p->ai_addr;
#ifdef _WIN32
            const char *formatted = InetNtopA(AF_INET, (PVOID)&sin->sin_addr, addr_str, sizeof(addr_str));
#else
            const char *formatted = inet_ntop(AF_INET, &sin->sin_addr, addr_str, sizeof(addr_str));
#endif
            if (formatted) {
                write_cstr(addr_str, out_addr, out_cap, out_len);
                if (out_family) *out_family = 4;
                freeaddrinfo(res);
                return 0;
            }
        } else if (p->ai_family == AF_INET6 && (size_t)p->ai_addrlen >= sizeof(struct sockaddr_in6)) {
            const struct sockaddr_in6 *sin6 = (const struct sockaddr_in6 *)p->ai_addr;
#ifdef _WIN32
            const char *formatted = InetNtopA(AF_INET6, (PVOID)&sin6->sin6_addr, addr_str, sizeof(addr_str));
#else
            const char *formatted = inet_ntop(AF_INET6, &sin6->sin6_addr, addr_str, sizeof(addr_str));
#endif
            if (formatted) {
                write_cstr(addr_str, out_addr, out_cap, out_len);
                if (out_family) *out_family = 6;
                freeaddrinfo(res);
                return 0;
            }
        }
    }

    freeaddrinfo(res);
    write_cstr("no IPv4 or IPv6 address found", err_buf, err_cap, err_len);
    return -1;
}
