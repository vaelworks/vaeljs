/* Cross-platform zero-dependency OS, TTY, DNS, FS, and network shim for vaeljs.os_native. */
#ifndef _WIN32
#ifndef _POSIX_C_SOURCE
#define _POSIX_C_SOURCE 200809L
#endif
#ifdef __linux__
#ifndef _DEFAULT_SOURCE
#define _DEFAULT_SOURCE
#endif
#endif
#endif

#ifdef __APPLE__
#ifndef _DARWIN_C_SOURCE
#define _DARWIN_C_SOURCE
#endif
#endif

#include <errno.h>
#include <inttypes.h>
#include <math.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#ifdef _WIN32
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <winsock2.h>
#include <ws2tcpip.h>
#include <windows.h>
#include <io.h>
#include <sys/stat.h>
#else
#include <arpa/inet.h>
#include <dirent.h>
#include <ifaddrs.h>
#include <net/if.h>
#include <netdb.h>
#include <netinet/in.h>
#include <pwd.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/types.h>
#include <sys/utsname.h>
#include <unistd.h>
#ifdef __linux__
#include <netpacket/packet.h>
#include <sys/sysinfo.h>
#endif
#ifdef __APPLE__
#include <mach/mach.h>
#include <mach/mach_host.h>
#include <mach-o/dyld.h>
#include <net/if_dl.h>
#include <sys/sysctl.h>
#include <sys/time.h>
#include <time.h>
#endif
#endif

#define VAEL_MAX_PATH_LEN 4000u
#define VAEL_ERR_BUF_TOO_SMALL (-2)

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

static void write_errno(
    int err_num,
    const char *fallback,
    uint8_t *buf,
    size_t cap,
    size_t *out_len
) {
#ifdef _WIN32
    char msg[256];
    if (strerror_s(msg, sizeof(msg), err_num) == 0 && msg[0] != '\0') {
        write_cstr(msg, buf, cap, out_len);
    } else {
        write_cstr(fallback, buf, cap, out_len);
    }
#elif defined(__GLIBC__) && defined(_GNU_SOURCE)
    char msg[256];
    const char *s = strerror_r(err_num, msg, sizeof(msg));
    if (s && s[0] != '\0') {
        write_cstr(s, buf, cap, out_len);
    } else {
        write_cstr(fallback, buf, cap, out_len);
    }
#else
    char msg[256];
    if (strerror_r(err_num, msg, sizeof(msg)) == 0 && msg[0] != '\0') {
        write_cstr(msg, buf, cap, out_len);
    } else {
        write_cstr(fallback, buf, cap, out_len);
    }
#endif
}

#ifdef _WIN32
static void write_win_error(
    DWORD code,
    const char *fallback,
    uint8_t *buf,
    size_t cap,
    size_t *out_len
) {
    char msg_buf[256];
    DWORD n = FormatMessageA(
        FORMAT_MESSAGE_FROM_SYSTEM | FORMAT_MESSAGE_IGNORE_INSERTS,
        NULL,
        code,
        0,
        msg_buf,
        (DWORD)sizeof(msg_buf),
        NULL
    );
    while (n > 0 && (msg_buf[n - 1] == '\r' || msg_buf[n - 1] == '\n' || msg_buf[n - 1] == ' ')) {
        n--;
    }
    if (n > 0) {
        write_buf(msg_buf, (size_t)n, buf, cap, out_len);
    } else {
        write_cstr(fallback, buf, cap, out_len);
    }
}
#endif

/* Bounds-checked JSON buffer builder. Never produces truncated JSON on overflow:
 * tracks total required length and returns VAEL_ERR_BUF_TOO_SMALL so caller can retry. */
typedef struct {
    char *buf;
    size_t cap;
    size_t len;
    int overflow;
} JsonBuf;

static void jb_init(JsonBuf *jb, uint8_t *buf, size_t cap) {
    jb->buf = (char *)buf;
    jb->cap = cap;
    jb->len = 0;
    jb->overflow = 0;
}

static void jb_putc(JsonBuf *jb, char c) {
    if (jb->buf != NULL && jb->len < jb->cap) {
        jb->buf[jb->len] = c;
    } else {
        jb->overflow = 1;
    }
    jb->len++;
}

static void jb_puts(JsonBuf *jb, const char *s) {
    if (!s) return;
    while (*s != '\0') {
        jb_putc(jb, *s++);
    }
}

static void jb_put_str(JsonBuf *jb, const char *s) {
    static const char hex[] = "0123456789abcdef";
    jb_putc(jb, '"');
    if (s) {
        for (const unsigned char *p = (const unsigned char *)s; *p != '\0'; p++) {
            unsigned char b = *p;
            if (b == '"') {
                jb_puts(jb, "\\\"");
            } else if (b == '\\') {
                jb_puts(jb, "\\\\");
            } else if (b == 0x08u) {
                jb_puts(jb, "\\b");
            } else if (b == 0x0cu) {
                jb_puts(jb, "\\f");
            } else if (b == '\n') {
                jb_puts(jb, "\\n");
            } else if (b == '\r') {
                jb_puts(jb, "\\r");
            } else if (b == '\t') {
                jb_puts(jb, "\\t");
            } else if (b < 0x20u) {
                jb_puts(jb, "\\u00");
                jb_putc(jb, hex[(b >> 4u) & 0x0fu]);
                jb_putc(jb, hex[b & 0x0fu]);
            } else {
                jb_putc(jb, (char)b);
            }
        }
    }
    jb_putc(jb, '"');
}

static void jb_put_i64(JsonBuf *jb, int64_t v) {
    char tmp[32];
    int n = snprintf(tmp, sizeof(tmp), "%" PRId64, v);
    if (n > 0) {
        jb_puts(jb, tmp);
    } else {
        jb_putc(jb, '0');
    }
}

static void jb_put_u64(JsonBuf *jb, uint64_t v) {
    char tmp[32];
    int n = snprintf(tmp, sizeof(tmp), "%" PRIu64, v);
    if (n > 0) {
        jb_puts(jb, tmp);
    } else {
        jb_putc(jb, '0');
    }
}

static void jb_put_f64(JsonBuf *jb, double v) {
    if (!isfinite(v)) {
        jb_putc(jb, '0');
        return;
    }
    if (v == 0.0) {
        v = 0.0;
    }
    char tmp[64];
    int n = snprintf(tmp, sizeof(tmp), "%.6g", v);
    if (n > 0) {
        for (char *p = tmp; *p != '\0'; p++) {
            if (*p == ',') {
                *p = '.';
            }
        }
        jb_puts(jb, tmp);
    } else {
        jb_putc(jb, '0');
    }
}

#ifndef _WIN32
static void jb_put_bool(JsonBuf *jb, int v) {
    jb_puts(jb, v ? "true" : "false");
}
#endif

static int32_t jb_finish(const JsonBuf *jb, size_t *out_len) {
    if (out_len) *out_len = jb->len;
    if (jb->overflow) {
        return VAEL_ERR_BUF_TOO_SMALL;
    }
    return 0;
}

#ifndef _WIN32
static const char *normalize_arch(const char *m) {
    if (!m || m[0] == '\0') return "unknown";
    if (strcmp(m, "x86_64") == 0 || strcmp(m, "amd64") == 0 || strcmp(m, "AMD64") == 0) {
        return "x64";
    }
    if (strcmp(m, "aarch64") == 0 || strcmp(m, "arm64") == 0 || strcmp(m, "ARM64") == 0) {
        return "arm64";
    }
    if (strcmp(m, "i386") == 0 || strcmp(m, "i686") == 0 || strcmp(m, "x86") == 0) {
        return "ia32";
    }
    return m;
}
#endif

#ifdef _WIN32
typedef struct {
    ULONG dwOSVersionInfoSize;
    ULONG dwMajorVersion;
    ULONG dwMinorVersion;
    ULONG dwBuildNumber;
    ULONG dwPlatformId;
    WCHAR szCSDVersion[128];
} VaelRtlOsVersionInfoW;

typedef LONG (WINAPI *VaelRtlGetVersionFn)(VaelRtlOsVersionInfoW *);
typedef BOOLEAN (WINAPI *VaelRtlGenRandomFn)(PVOID, ULONG);

static int win_fill_random(uint8_t *buf, size_t len) {
    HMODULE advapi = GetModuleHandleA("advapi32.dll");
    if (!advapi) return 0;
    FARPROC proc = GetProcAddress(advapi, "SystemFunction036");
    if (!proc) return 0;
    VaelRtlGenRandomFn fn = NULL;
    memcpy(&fn, &proc, sizeof(fn));
    if (!fn) return 0;
    return fn(buf, (ULONG)len) ? 1 : 0;
}

static void win_get_os_version(ULONG *major, ULONG *minor, ULONG *build) {
    *major = 10;
    *minor = 0;
    *build = 0;
    HMODULE ntdll = GetModuleHandleA("ntdll.dll");
    if (!ntdll) return;
    FARPROC proc = GetProcAddress(ntdll, "RtlGetVersion");
    if (!proc) return;
    VaelRtlGetVersionFn fn = NULL;
    memcpy(&fn, &proc, sizeof(fn));
    if (!fn) return;
    VaelRtlOsVersionInfoW info;
    memset(&info, 0, sizeof(info));
    info.dwOSVersionInfoSize = (ULONG)sizeof(info);
    if (fn(&info) == 0) {
        *major = info.dwMajorVersion;
        *minor = info.dwMinorVersion;
        *build = info.dwBuildNumber;
    }
}

static const char *win_arch_str(WORD proc_arch) {
    switch (proc_arch) {
        case PROCESSOR_ARCHITECTURE_AMD64: return "x64";
        case PROCESSOR_ARCHITECTURE_ARM64: return "arm64";
        case PROCESSOR_ARCHITECTURE_INTEL: return "ia32";
        case PROCESSOR_ARCHITECTURE_ARM:   return "arm";
        default: return "unknown";
    }
}

static const char *win_machine_str(WORD proc_arch) {
    switch (proc_arch) {
        case PROCESSOR_ARCHITECTURE_AMD64: return "x86_64";
        case PROCESSOR_ARCHITECTURE_ARM64: return "aarch64";
        case PROCESSOR_ARCHITECTURE_INTEL: return "i686";
        case PROCESSOR_ARCHITECTURE_ARM:   return "arm";
        default: return "unknown";
    }
}
#endif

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
        write_win_error((DWORD)rc, "getaddrinfo failed", err_buf, err_cap, err_len);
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

int32_t vael_os_mkdtemp(
    const uint8_t *prefix,
    size_t prefix_len,
    uint8_t *out_path,
    size_t out_cap,
    size_t *out_len,
    uint8_t *err_buf,
    size_t err_cap,
    size_t *err_len
) {
    if (out_len) *out_len = 0;
    if (err_len) *err_len = 0;

    if (!prefix || prefix_len == 0 || prefix_len > VAEL_MAX_PATH_LEN ||
        memchr(prefix, '\0', prefix_len) != NULL) {
        write_cstr("invalid mkdtemp prefix", err_buf, err_cap, err_len);
        return -1;
    }

    if (!out_path || prefix_len + 6 > out_cap) {
        write_cstr("output buffer too small", err_buf, err_cap, err_len);
        return -1;
    }

#ifdef _WIN32
    static volatile LONG vael_mkdtemp_seq = 0;
    static const char alphabet[] = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    char candidate[VAEL_MAX_PATH_LEN + 16];
    memcpy(candidate, prefix, prefix_len);

    uint64_t state = ((uint64_t)GetCurrentProcessId() << 32) ^
                     (uint64_t)GetTickCount64() ^
                     ((uint64_t)(ULONG)InterlockedIncrement(&vael_mkdtemp_seq) * 0x9e3779b97f4a7c15ULL);
    if (state == 0) state = 0xdeadbeefcafebabeULL;

    for (int attempt = 0; attempt < 128; attempt++) {
        uint8_t rnd[6];
        if (win_fill_random(rnd, sizeof(rnd))) {
            for (int i = 0; i < 6; i++) {
                candidate[prefix_len + (size_t)i] = alphabet[rnd[i] % (sizeof(alphabet) - 1u)];
            }
        } else {
            for (int i = 0; i < 6; i++) {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                candidate[prefix_len + (size_t)i] = alphabet[state % (sizeof(alphabet) - 1u)];
            }
        }
        candidate[prefix_len + 6] = '\0';
        if (CreateDirectoryA(candidate, NULL)) {
            size_t total = prefix_len + 6;
            if (total > out_cap) {
                RemoveDirectoryA(candidate);
                write_cstr("output buffer too small", err_buf, err_cap, err_len);
                return -1;
            }
            write_buf(candidate, total, out_path, out_cap, out_len);
            return 0;
        }
        DWORD err = GetLastError();
        if (err != ERROR_ALREADY_EXISTS) {
            write_win_error(err, "CreateDirectoryA failed", err_buf, err_cap, err_len);
            return -1;
        }
    }
    write_cstr("mkdtemp failed: could not find unique directory name", err_buf, err_cap, err_len);
    return -1;
#else
    char tmpl[VAEL_MAX_PATH_LEN + 16];
    memcpy(tmpl, prefix, prefix_len);
    memcpy(tmpl + prefix_len, "XXXXXX", 7);

    char *created = mkdtemp(tmpl);
    if (!created) {
        write_errno(errno, "mkdtemp failed", err_buf, err_cap, err_len);
        return -1;
    }
    size_t total = strlen(created);
    if (total > out_cap) {
        rmdir(created);
        write_cstr("output buffer too small", err_buf, err_cap, err_len);
        return -1;
    }
    write_buf(created, total, out_path, out_cap, out_len);
    return 0;
#endif
}

int32_t vael_os_chmod(
    const uint8_t *path,
    size_t path_len,
    uint32_t mode,
    uint8_t *err_buf,
    size_t err_cap,
    size_t *err_len
) {
    if (err_len) *err_len = 0;

    if (!path || path_len == 0 || path_len > VAEL_MAX_PATH_LEN ||
        memchr(path, '\0', path_len) != NULL) {
        write_cstr("invalid path", err_buf, err_cap, err_len);
        return -1;
    }

    char cpath[VAEL_MAX_PATH_LEN + 1];
    memcpy(cpath, path, path_len);
    cpath[path_len] = '\0';

#ifdef _WIN32
    int wmode = (mode & 0200u) ? (_S_IREAD | _S_IWRITE) : _S_IREAD;
    if (_chmod(cpath, wmode) != 0) {
        write_errno(errno, "_chmod failed", err_buf, err_cap, err_len);
        return -1;
    }
    return 0;
#else
    if (chmod(cpath, (mode_t)mode) != 0) {
        write_errno(errno, "chmod failed", err_buf, err_cap, err_len);
        return -1;
    }
    return 0;
#endif
}

/* Compact stat: "<kind>,<size>,<mode>,<ino>,<dev>,<mtime_ms>" with kind
 * F (regular file), D (directory), L (symlink), or O (other). Returns 0 on
 * success, -1 on error, or VAEL_ERR_BUF_TOO_SMALL (-2) with *out_len set to
 * the needed size. Follows symbolic links, matching Node's fs.statSync. */
int32_t vael_os_stat_compact(
    const uint8_t *path,
    size_t path_len,
    uint8_t *out_buf,
    size_t out_cap,
    size_t *out_len
) {
    if (out_len) *out_len = 0;
    if (!path || path_len == 0 || path_len > VAEL_MAX_PATH_LEN ||
        memchr(path, '\0', path_len) != NULL || !out_buf || out_cap == 0) {
        return -1;
    }
    char cpath[VAEL_MAX_PATH_LEN + 1];
    memcpy(cpath, path, path_len);
    cpath[path_len] = '\0';

#ifdef _WIN32
    struct _stat64 st;
    if (_stat64(cpath, &st) != 0) {
        return -1;
    }
    int64_t mtime_ms = (int64_t)st.st_mtime * 1000LL;
    uint64_t fsize = st.st_size < 0 ? 0 : (uint64_t)st.st_size;
    uint64_t fino = (uint64_t)st.st_ino;
    uint64_t fdev = (uint64_t)st.st_dev;
    uint32_t fmode = (uint32_t)st.st_mode;
#else
    struct stat st;
    if (stat(cpath, &st) != 0) {
        return -1;
    }
#if defined(__linux__)
    int64_t mtime_ms = (int64_t)st.st_mtim.tv_sec * 1000LL + (int64_t)(st.st_mtim.tv_nsec / 1000000);
#elif defined(__APPLE__)
    int64_t mtime_ms = (int64_t)st.st_mtimespec.tv_sec * 1000LL + (int64_t)(st.st_mtimespec.tv_nsec / 1000000);
#else
    int64_t mtime_ms = (int64_t)st.st_mtime * 1000LL;
#endif
    uint64_t fsize = st.st_size < 0 ? 0 : (uint64_t)st.st_size;
    uint64_t fino = (uint64_t)st.st_ino;
    uint64_t fdev = (uint64_t)st.st_dev;
    uint32_t fmode = (uint32_t)st.st_mode;
#endif

    char kind = 'O';
    if (S_ISREG(fmode)) {
        kind = 'F';
    } else if (S_ISDIR(fmode)) {
        kind = 'D';
#ifdef S_ISLNK
    } else if (S_ISLNK(fmode)) {
        kind = 'L';
#endif
    }

    char tmp[128];
    int n = snprintf(
        tmp,
        sizeof(tmp),
        "%c,%" PRIu64 ",%" PRIu32 ",%" PRIu64 ",%" PRIu64 ",%" PRId64,
        kind,
        fsize,
        fmode,
        fino,
        fdev,
        mtime_ms
    );
    if (n < 0) {
        return -1;
    }
    if ((size_t)n >= out_cap) {
        if (out_len) *out_len = (size_t)n;
        return VAEL_ERR_BUF_TOO_SMALL;
    }
    memcpy(out_buf, tmp, (size_t)n);
    if (out_len) *out_len = (size_t)n;
    return 0;
}

/* Fast readdir: writes "N" followed by newline-separated entry names (no
 * trailing newline, "." and ".." skipped) into the output buffer. Returns 0
 * on success, -1 on error, -2 when the caller must fall back (an entry
 * contains '\n', or on Windows), and -3 with *out_len set to the needed
 * size when the output buffer is too small. */
int32_t vael_os_readdir_fast(
    const uint8_t *path,
    size_t path_len,
    uint8_t *out_buf,
    size_t out_cap,
    size_t *out_len
) {
    if (out_len) *out_len = 0;
#ifdef _WIN32
    (void)path;
    (void)path_len;
    (void)out_buf;
    (void)out_cap;
    return -2;
#else
    if (!path || path_len == 0 || path_len > VAEL_MAX_PATH_LEN ||
        memchr(path, '\0', path_len) != NULL) {
        return -1;
    }
    char cpath[VAEL_MAX_PATH_LEN + 1];
    memcpy(cpath, path, path_len);
    cpath[path_len] = '\0';

    DIR *dir = opendir(cpath);
    if (!dir) {
        return -1;
    }

    size_t needed = 1;
    int overflow = 0;
    int bad_name = 0;
    if (out_buf && out_cap > 0) {
        out_buf[0] = 'N';
    } else {
        overflow = 1;
    }

    errno = 0;
    struct dirent *ent;
    while ((ent = readdir(dir)) != NULL) {
        const char *name = ent->d_name;
        if (strcmp(name, ".") == 0 || strcmp(name, "..") == 0) {
            continue;
        }
        if (strchr(name, '\n') != NULL) {
            bad_name = 1;
            break;
        }
        size_t nl = strlen(name);
        size_t add = (needed > 1 ? 1u : 0u) + nl;
        if (!overflow && needed + add <= out_cap) {
            if (needed > 1) {
                out_buf[needed++] = '\n';
            }
            memcpy(out_buf + needed, name, nl);
            needed += nl;
        } else {
            overflow = 1;
            needed += add;
        }
    }
    int read_err = errno;
    closedir(dir);

    if (bad_name) {
        if (out_len) *out_len = 0;
        return -2;
    }
    if (read_err != 0) {
        if (out_len) *out_len = 0;
        return -1;
    }
    if (out_len) *out_len = needed;
    return overflow ? -3 : 0;
#endif
}

int32_t vael_os_user_json(uint8_t *out_buf, size_t out_cap, size_t *out_len) {
    JsonBuf jb;
    jb_init(&jb, out_buf, out_cap);

#ifdef _WIN32
    char uname[256];
    DWORD ulen = (DWORD)sizeof(uname);
    const char *username = "";
    if (GetUserNameA(uname, &ulen) && ulen > 0) {
        uname[sizeof(uname) - 1] = '\0';
        username = uname;
    } else {
        const char *env_u = getenv("USERNAME");
        if (env_u) username = env_u;
    }
    const char *home = getenv("USERPROFILE");
    if (!home) home = "";
    const char *shell = getenv("COMSPEC");
    if (!shell) shell = "";

    jb_puts(&jb, "{\"uid\":-1,\"gid\":-1,\"username\":");
    jb_put_str(&jb, username);
    jb_puts(&jb, ",\"homedir\":");
    jb_put_str(&jb, home);
    jb_puts(&jb, ",\"shell\":");
    jb_put_str(&jb, shell);
    jb_putc(&jb, '}');
#else
    uid_t uid = getuid();
    gid_t gid = getgid();
    struct passwd pwd;
    struct passwd *res = NULL;
    char pwbuf[4096];

    const char *username = "";
    const char *home = "";
    const char *shell = "";

    if (getpwuid_r(uid, &pwd, pwbuf, sizeof(pwbuf), &res) == 0 && res != NULL) {
        if (res->pw_name) username = res->pw_name;
        if (res->pw_dir) home = res->pw_dir;
        if (res->pw_shell) shell = res->pw_shell;
    } else {
        const char *u = getenv("USER");
        if (!u) u = getenv("LOGNAME");
        if (u) username = u;
        const char *h = getenv("HOME");
        if (h) home = h;
        const char *s = getenv("SHELL");
        if (s) shell = s;
    }

    jb_puts(&jb, "{\"uid\":");
    jb_put_i64(&jb, (int64_t)uid);
    jb_puts(&jb, ",\"gid\":");
    jb_put_i64(&jb, (int64_t)gid);
    jb_puts(&jb, ",\"username\":");
    jb_put_str(&jb, username);
    jb_puts(&jb, ",\"homedir\":");
    jb_put_str(&jb, home);
    jb_puts(&jb, ",\"shell\":");
    jb_put_str(&jb, shell);
    jb_putc(&jb, '}');
#endif

    return jb_finish(&jb, out_len);
}

int32_t vael_os_sysinfo_json(uint8_t *out_buf, size_t out_cap, size_t *out_len) {
    JsonBuf jb;
    jb_init(&jb, out_buf, out_cap);

    uint64_t totalmem = 0;
    uint64_t freemem = 0;
    uint64_t uptime = 0;
    double load[3] = {0.0, 0.0, 0.0};
    uint32_t cpus = vael_os_cpu_count();
    char host[256];
    host[0] = '\0';
    const char *platform = "unknown";
    const char *arch = "unknown";
    char release[256];
    release[0] = '\0';

#ifdef _WIN32
    platform = "win32";
    MEMORYSTATUSEX ms;
    memset(&ms, 0, sizeof(ms));
    ms.dwLength = (DWORD)sizeof(ms);
    if (GlobalMemoryStatusEx(&ms)) {
        totalmem = (uint64_t)ms.ullTotalPhys;
        freemem = (uint64_t)ms.ullAvailPhys;
    }
    uptime = (uint64_t)(GetTickCount64() / 1000ULL);
    SYSTEM_INFO si;
    GetSystemInfo(&si);
    arch = win_arch_str(si.wProcessorArchitecture);
    DWORD hsz = (DWORD)sizeof(host);
    if (!GetComputerNameA(host, &hsz)) {
        host[0] = '\0';
    } else {
        host[sizeof(host) - 1] = '\0';
    }
    ULONG major = 10, minor = 0, build = 0;
    win_get_os_version(&major, &minor, &build);
    snprintf(release, sizeof(release), "%lu.%lu.%lu",
             (unsigned long)major, (unsigned long)minor, (unsigned long)build);
#elif defined(__linux__)
    platform = "linux";
    struct sysinfo si;
    if (sysinfo(&si) == 0) {
        uint64_t unit = si.mem_unit ? (uint64_t)si.mem_unit : 1ULL;
        totalmem = (uint64_t)si.totalram * unit;
        freemem = (uint64_t)si.freeram * unit;
        uptime = si.uptime > 0 ? (uint64_t)si.uptime : 0ULL;
    }
    if (getloadavg(load, 3) < 0) {
        load[0] = load[1] = load[2] = 0.0;
    }
    if (gethostname(host, sizeof(host)) != 0) {
        host[0] = '\0';
    }
    host[sizeof(host) - 1] = '\0';
    struct utsname u;
    memset(&u, 0, sizeof(u));
    if (uname(&u) == 0) {
        arch = normalize_arch(u.machine);
        snprintf(release, sizeof(release), "%s", u.release);
    }
#elif defined(__APPLE__)
    platform = "darwin";
    {
        uint64_t memsize = 0;
        size_t msz = sizeof(memsize);
        if (sysctlbyname("hw.memsize", &memsize, &msz, NULL, 0) == 0) {
            totalmem = memsize;
        }
    }
    {
        mach_port_t mhost = mach_host_self();
        vm_size_t page_size = 0;
        if (host_page_size(mhost, &page_size) == KERN_SUCCESS) {
            vm_statistics64_data_t vm_stat;
            mach_msg_type_number_t count = HOST_VM_INFO64_COUNT;
            if (host_statistics64(mhost, HOST_VM_INFO64, (host_info64_t)&vm_stat, &count) == KERN_SUCCESS) {
                freemem = (uint64_t)vm_stat.free_count * (uint64_t)page_size;
            }
        }
        mach_port_deallocate(mach_task_self(), mhost);
    }
    {
        struct timeval boottime;
        size_t bsz = sizeof(boottime);
        int mib[2] = {CTL_KERN, KERN_BOOTTIME};
        if (sysctl(mib, 2, &boottime, &bsz, NULL, 0) == 0 && boottime.tv_sec > 0) {
            time_t now = time(NULL);
            if (now > boottime.tv_sec) {
                uptime = (uint64_t)(now - boottime.tv_sec);
            }
        }
    }
    if (getloadavg(load, 3) < 0) {
        load[0] = load[1] = load[2] = 0.0;
    }
    if (gethostname(host, sizeof(host)) != 0) {
        host[0] = '\0';
    }
    host[sizeof(host) - 1] = '\0';
    struct utsname u;
    memset(&u, 0, sizeof(u));
    if (uname(&u) == 0) {
        arch = normalize_arch(u.machine);
        snprintf(release, sizeof(release), "%s", u.release);
    }
#else
    if (gethostname(host, sizeof(host)) != 0) {
        host[0] = '\0';
    }
    host[sizeof(host) - 1] = '\0';
    struct utsname u;
    memset(&u, 0, sizeof(u));
    if (uname(&u) == 0) {
        arch = normalize_arch(u.machine);
        snprintf(release, sizeof(release), "%s", u.release);
    }
#endif

    jb_puts(&jb, "{\"totalmem\":");
    jb_put_u64(&jb, totalmem);
    jb_puts(&jb, ",\"freemem\":");
    jb_put_u64(&jb, freemem);
    jb_puts(&jb, ",\"uptime\":");
    jb_put_u64(&jb, uptime);
    jb_puts(&jb, ",\"loadavg\":[");
    jb_put_f64(&jb, load[0]);
    jb_putc(&jb, ',');
    jb_put_f64(&jb, load[1]);
    jb_putc(&jb, ',');
    jb_put_f64(&jb, load[2]);
    jb_puts(&jb, "],\"cpus\":");
    jb_put_u64(&jb, (uint64_t)cpus);
    jb_puts(&jb, ",\"hostname\":");
    jb_put_str(&jb, host);
    jb_puts(&jb, ",\"platform\":");
    jb_put_str(&jb, platform);
    jb_puts(&jb, ",\"arch\":");
    jb_put_str(&jb, arch);
    jb_puts(&jb, ",\"release\":");
    jb_put_str(&jb, release);
    jb_putc(&jb, '}');

    return jb_finish(&jb, out_len);
}

#ifdef __linux__
static void copy_os_release_val(const char *val, char *dst, size_t dst_cap) {
    if (!val || !dst || dst_cap == 0) return;
    size_t len = strlen(val);
    while (len > 0 && (val[len - 1] == '\n' || val[len - 1] == '\r')) {
        len--;
    }
    const char *start = val;
    if (len >= 2 && ((start[0] == '"' && start[len - 1] == '"') ||
                     (start[0] == '\'' && start[len - 1] == '\''))) {
        start++;
        len -= 2;
    }
    size_t out = 0;
    for (size_t i = 0; i < len && out + 1 < dst_cap; i++) {
        if (start[i] == '\\' && i + 1 < len &&
            (start[i + 1] == '"' || start[i + 1] == '\\' || start[i + 1] == '$' || start[i + 1] == '`')) {
            i++;
        }
        dst[out++] = start[i];
    }
    dst[out] = '\0';
}

static void parse_etc_os_release(
    char *id, size_t id_cap,
    char *name, size_t name_cap,
    char *pretty, size_t pretty_cap,
    char *ver_id, size_t ver_id_cap,
    char *ver_str, size_t ver_str_cap
) {
    FILE *f = fopen("/etc/os-release", "r");
    if (!f) {
        f = fopen("/usr/lib/os-release", "r");
    }
    if (!f) return;

    char line[512];
    while (fgets(line, (int)sizeof(line), f) != NULL) {
        char *p = line;
        while (*p == ' ' || *p == '\t') p++;
        if (*p == '#' || *p == '\0' || *p == '\n' || *p == '\r') continue;
        char *eq = strchr(p, '=');
        if (!eq) continue;
        *eq = '\0';
        const char *key = p;
        const char *val = eq + 1;

        if (strcmp(key, "ID") == 0) {
            copy_os_release_val(val, id, id_cap);
        } else if (strcmp(key, "NAME") == 0) {
            copy_os_release_val(val, name, name_cap);
        } else if (strcmp(key, "PRETTY_NAME") == 0) {
            copy_os_release_val(val, pretty, pretty_cap);
        } else if (strcmp(key, "VERSION_ID") == 0) {
            copy_os_release_val(val, ver_id, ver_id_cap);
        } else if (strcmp(key, "VERSION") == 0) {
            copy_os_release_val(val, ver_str, ver_str_cap);
        }
    }
    fclose(f);
}
#endif

int32_t vael_os_release_json(uint8_t *out_buf, size_t out_cap, size_t *out_len) {
    JsonBuf jb;
    jb_init(&jb, out_buf, out_cap);

    char sysname[128] = "";
    char release[128] = "";
    char version[256] = "";
    char machine[128] = "";
    char id[128] = "";
    char name[128] = "";
    char pretty[512] = "";
    char version_id[128] = "";

#ifdef _WIN32
    ULONG major = 10, minor = 0, build = 0;
    win_get_os_version(&major, &minor, &build);
    SYSTEM_INFO si;
    GetSystemInfo(&si);
    snprintf(sysname, sizeof(sysname), "Windows_NT");
    snprintf(release, sizeof(release), "%lu.%lu.%lu",
             (unsigned long)major, (unsigned long)minor, (unsigned long)build);
    snprintf(version, sizeof(version), "Windows %lu.%lu.%lu",
             (unsigned long)major, (unsigned long)minor, (unsigned long)build);
    snprintf(machine, sizeof(machine), "%s", win_machine_str(si.wProcessorArchitecture));
    snprintf(id, sizeof(id), "windows");
    snprintf(name, sizeof(name), "Windows");
    snprintf(version_id, sizeof(version_id), "%lu.%lu",
             (unsigned long)major, (unsigned long)minor);
    snprintf(pretty, sizeof(pretty), "Windows %lu.%lu (Build %lu)",
             (unsigned long)major, (unsigned long)minor, (unsigned long)build);
#elif defined(__linux__)
    struct utsname u;
    memset(&u, 0, sizeof(u));
    if (uname(&u) == 0) {
        snprintf(sysname, sizeof(sysname), "%s", u.sysname);
        snprintf(release, sizeof(release), "%s", u.release);
        snprintf(version, sizeof(version), "%s", u.version);
        snprintf(machine, sizeof(machine), "%s", u.machine);
    }
    char os_ver[256] = "";
    parse_etc_os_release(
        id, sizeof(id),
        name, sizeof(name),
        pretty, sizeof(pretty),
        version_id, sizeof(version_id),
        os_ver, sizeof(os_ver)
    );
    if (version[0] == '\0' && os_ver[0] != '\0') {
        snprintf(version, sizeof(version), "%s", os_ver);
    }
    if (id[0] == '\0') snprintf(id, sizeof(id), "linux");
    if (name[0] == '\0') snprintf(name, sizeof(name), "Linux");
    if (pretty[0] == '\0') {
        if (os_ver[0] != '\0') {
            snprintf(pretty, sizeof(pretty), "%s %s", name, os_ver);
        } else {
            snprintf(pretty, sizeof(pretty), "%s", name);
        }
    }
#elif defined(__APPLE__)
    struct utsname u;
    memset(&u, 0, sizeof(u));
    if (uname(&u) == 0) {
        snprintf(sysname, sizeof(sysname), "%s", u.sysname);
        snprintf(release, sizeof(release), "%s", u.release);
        snprintf(version, sizeof(version), "%s", u.version);
        snprintf(machine, sizeof(machine), "%s", u.machine);
    }
    char prod_ver[128] = "";
    size_t psz = sizeof(prod_ver);
    if (sysctlbyname("kern.osproductversion", prod_ver, &psz, NULL, 0) != 0) {
        prod_ver[0] = '\0';
    }
    prod_ver[sizeof(prod_ver) - 1] = '\0';

    char os_build[128] = "";
    size_t bsz = sizeof(os_build);
    if (sysctlbyname("kern.osversion", os_build, &bsz, NULL, 0) != 0) {
        os_build[0] = '\0';
    }
    os_build[sizeof(os_build) - 1] = '\0';

    snprintf(id, sizeof(id), "darwin");
    snprintf(name, sizeof(name), "macOS");
    snprintf(version_id, sizeof(version_id), "%s", prod_ver);
    if (prod_ver[0] != '\0' && os_build[0] != '\0') {
        snprintf(pretty, sizeof(pretty), "macOS %s (%s)", prod_ver, os_build);
    } else if (prod_ver[0] != '\0') {
        snprintf(pretty, sizeof(pretty), "macOS %s", prod_ver);
    } else {
        snprintf(pretty, sizeof(pretty), "macOS");
    }
#else
    struct utsname u;
    memset(&u, 0, sizeof(u));
    if (uname(&u) == 0) {
        snprintf(sysname, sizeof(sysname), "%s", u.sysname);
        snprintf(release, sizeof(release), "%s", u.release);
        snprintf(version, sizeof(version), "%s", u.version);
        snprintf(machine, sizeof(machine), "%s", u.machine);
    }
#endif

    jb_puts(&jb, "{\"sysname\":");
    jb_put_str(&jb, sysname);
    jb_puts(&jb, ",\"release\":");
    jb_put_str(&jb, release);
    jb_puts(&jb, ",\"version\":");
    jb_put_str(&jb, version);
    jb_puts(&jb, ",\"machine\":");
    jb_put_str(&jb, machine);
    jb_puts(&jb, ",\"id\":");
    jb_put_str(&jb, id);
    jb_puts(&jb, ",\"name\":");
    jb_put_str(&jb, name);
    jb_puts(&jb, ",\"prettyName\":");
    jb_put_str(&jb, pretty);
    jb_puts(&jb, ",\"versionId\":");
    jb_put_str(&jb, version_id);
    jb_putc(&jb, '}');

    return jb_finish(&jb, out_len);
}

int32_t vael_os_proc_json(uint8_t *out_buf, size_t out_cap, size_t *out_len) {
    JsonBuf jb;
    jb_init(&jb, out_buf, out_cap);

    int64_t pid = 0;
    int64_t ppid = 0;
    char cwd[4096];
    char exe[4096];
    cwd[0] = '\0';
    exe[0] = '\0';

#ifdef _WIN32
    pid = (int64_t)GetCurrentProcessId();
    ppid = 0;
    DWORD clen = GetCurrentDirectoryA((DWORD)sizeof(cwd), cwd);
    if (clen == 0 || clen >= (DWORD)sizeof(cwd)) {
        cwd[0] = '\0';
    }
    DWORD elen = GetModuleFileNameA(NULL, exe, (DWORD)sizeof(exe));
    if (elen == 0 || elen >= (DWORD)sizeof(exe)) {
        exe[0] = '\0';
    }
#else
    pid = (int64_t)getpid();
    ppid = (int64_t)getppid();
    if (!getcwd(cwd, sizeof(cwd))) {
        cwd[0] = '\0';
    }
    cwd[sizeof(cwd) - 1] = '\0';
#ifdef __linux__
    ssize_t elen = readlink("/proc/self/exe", exe, sizeof(exe) - 1);
    if (elen > 0 && (size_t)elen < sizeof(exe) - 1) {
        exe[elen] = '\0';
    } else {
        exe[0] = '\0';
    }
#elif defined(__APPLE__)
    uint32_t esz = (uint32_t)sizeof(exe);
    if (_NSGetExecutablePath(exe, &esz) != 0) {
        exe[0] = '\0';
    }
    exe[sizeof(exe) - 1] = '\0';
#endif
#endif

    jb_puts(&jb, "{\"pid\":");
    jb_put_i64(&jb, pid);
    jb_puts(&jb, ",\"ppid\":");
    jb_put_i64(&jb, ppid);
    jb_puts(&jb, ",\"cwd\":");
    jb_put_str(&jb, cwd);
    jb_puts(&jb, ",\"exe\":");
    jb_put_str(&jb, exe);
    jb_putc(&jb, '}');

    return jb_finish(&jb, out_len);
}

#ifndef _WIN32
static uint32_t count_mask_bits(const uint8_t *bytes, size_t n) {
    uint32_t bits = 0;
    for (size_t i = 0; i < n; i++) {
        uint8_t b = bytes[i];
        while (b != 0) {
            bits += (b & 1u);
            b >>= 1u;
        }
    }
    return bits;
}

static void find_iface_mac(const struct ifaddrs *head, const char *name, char mac_out[18]) {
    snprintf(mac_out, 18, "00:00:00:00:00:00");
    if (!head || !name) return;

    for (const struct ifaddrs *p = head; p != NULL; p = p->ifa_next) {
        if (!p->ifa_name || !p->ifa_addr) continue;
        if (strcmp(p->ifa_name, name) != 0) continue;
#ifdef __linux__
        if (p->ifa_addr->sa_family == AF_PACKET) {
            const struct sockaddr_ll *sll = (const struct sockaddr_ll *)p->ifa_addr;
            if (sll->sll_halen == 6) {
                const unsigned char *a = sll->sll_addr;
                snprintf(mac_out, 18, "%02x:%02x:%02x:%02x:%02x:%02x",
                         a[0], a[1], a[2], a[3], a[4], a[5]);
                return;
            }
        }
#elif defined(__APPLE__)
        if (p->ifa_addr->sa_family == AF_LINK) {
            const struct sockaddr_dl *sdl = (const struct sockaddr_dl *)p->ifa_addr;
            if (sdl->sdl_alen == 6) {
                const unsigned char *a = (const unsigned char *)LLADDR(sdl);
                snprintf(mac_out, 18, "%02x:%02x:%02x:%02x:%02x:%02x",
                         a[0], a[1], a[2], a[3], a[4], a[5]);
                return;
            }
        }
#endif
    }
}

static int is_ip_addr(const struct ifaddrs *p) {
    if (!p || !p->ifa_name || !p->ifa_addr) return 0;
    int fam = p->ifa_addr->sa_family;
    return (fam == AF_INET || fam == AF_INET6);
}
#endif

int32_t vael_os_network_interfaces_json(uint8_t *out_buf, size_t out_cap, size_t *out_len) {
    JsonBuf jb;
    jb_init(&jb, out_buf, out_cap);

#ifdef _WIN32
    jb_puts(
        &jb,
        "{\"lo\":["
        "{\"address\":\"127.0.0.1\",\"netmask\":\"255.0.0.0\",\"family\":\"IPv4\","
        "\"mac\":\"00:00:00:00:00:00\",\"internal\":true,\"cidr\":\"127.0.0.1/8\"},"
        "{\"address\":\"::1\",\"netmask\":\"ffff:ffff:ffff:ffff:ffff:ffff:ffff:ffff\",\"family\":\"IPv6\","
        "\"mac\":\"00:00:00:00:00:00\",\"internal\":true,\"cidr\":\"::1/128\"}"
        "]}"
    );
#else
    struct ifaddrs *ifaddr = NULL;
    if (getifaddrs(&ifaddr) != 0 || !ifaddr) {
        jb_puts(&jb, "{}");
        return jb_finish(&jb, out_len);
    }

    jb_putc(&jb, '{');
    int first_iface = 1;

    for (const struct ifaddrs *cur = ifaddr; cur != NULL; cur = cur->ifa_next) {
        if (!is_ip_addr(cur)) continue;

        /* Skip if this interface name was already emitted earlier. */
        int seen = 0;
        for (const struct ifaddrs *prev = ifaddr; prev != cur; prev = prev->ifa_next) {
            if (is_ip_addr(prev) && strcmp(prev->ifa_name, cur->ifa_name) == 0) {
                seen = 1;
                break;
            }
        }
        if (seen) continue;

        char mac[18];
        find_iface_mac(ifaddr, cur->ifa_name, mac);

        if (!first_iface) jb_putc(&jb, ',');
        first_iface = 0;
        jb_put_str(&jb, cur->ifa_name);
        jb_puts(&jb, ":[");

        int first_entry = 1;
        for (const struct ifaddrs *p = cur; p != NULL; p = p->ifa_next) {
            if (!is_ip_addr(p) || strcmp(p->ifa_name, cur->ifa_name) != 0) continue;

            char addr_str[INET6_ADDRSTRLEN] = "";
            char mask_str[INET6_ADDRSTRLEN] = "";
            const char *family = "IPv4";
            uint32_t prefix = 0;

            if (p->ifa_addr->sa_family == AF_INET) {
                const struct sockaddr_in *sin = (const struct sockaddr_in *)p->ifa_addr;
                if (!inet_ntop(AF_INET, &sin->sin_addr, addr_str, sizeof(addr_str))) continue;
                family = "IPv4";
                if (p->ifa_netmask && p->ifa_netmask->sa_family == AF_INET) {
                    const struct sockaddr_in *msin = (const struct sockaddr_in *)p->ifa_netmask;
                    if (!inet_ntop(AF_INET, &msin->sin_addr, mask_str, sizeof(mask_str))) {
                        snprintf(mask_str, sizeof(mask_str), "255.255.255.255");
                        prefix = 32;
                    } else {
                        prefix = count_mask_bits((const uint8_t *)&msin->sin_addr, sizeof(msin->sin_addr));
                    }
                } else {
                    snprintf(mask_str, sizeof(mask_str), "255.255.255.255");
                    prefix = 32;
                }
            } else {
                const struct sockaddr_in6 *sin6 = (const struct sockaddr_in6 *)p->ifa_addr;
                if (!inet_ntop(AF_INET6, &sin6->sin6_addr, addr_str, sizeof(addr_str))) continue;
                family = "IPv6";
                if (p->ifa_netmask && p->ifa_netmask->sa_family == AF_INET6) {
                    const struct sockaddr_in6 *msin6 = (const struct sockaddr_in6 *)p->ifa_netmask;
                    if (!inet_ntop(AF_INET6, &msin6->sin6_addr, mask_str, sizeof(mask_str))) {
                        snprintf(mask_str, sizeof(mask_str), "ffff:ffff:ffff:ffff:ffff:ffff:ffff:ffff");
                        prefix = 128;
                    } else {
                        prefix = count_mask_bits(msin6->sin6_addr.s6_addr, 16);
                    }
                } else {
                    snprintf(mask_str, sizeof(mask_str), "ffff:ffff:ffff:ffff:ffff:ffff:ffff:ffff");
                    prefix = 128;
                }
            }

            char cidr[INET6_ADDRSTRLEN + 8];
            snprintf(cidr, sizeof(cidr), "%s/%u", addr_str, (unsigned)prefix);
            int internal = (p->ifa_flags & IFF_LOOPBACK) != 0 ? 1 : 0;

            if (!first_entry) jb_putc(&jb, ',');
            first_entry = 0;

            jb_puts(&jb, "{\"address\":");
            jb_put_str(&jb, addr_str);
            jb_puts(&jb, ",\"netmask\":");
            jb_put_str(&jb, mask_str);
            jb_puts(&jb, ",\"family\":");
            jb_put_str(&jb, family);
            jb_puts(&jb, ",\"mac\":");
            jb_put_str(&jb, mac);
            jb_puts(&jb, ",\"internal\":");
            jb_put_bool(&jb, internal);
            jb_puts(&jb, ",\"cidr\":");
            jb_put_str(&jb, cidr);
            jb_putc(&jb, '}');
        }

        jb_putc(&jb, ']');
    }

    jb_putc(&jb, '}');
    freeifaddrs(ifaddr);
#endif

    return jb_finish(&jb, out_len);
}
