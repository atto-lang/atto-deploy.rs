/* Loaded into a program by `atto-deploy-crash record`. Writes down, in order, what the program does to the files of
 * one directory (ATTO_TRACE_STORE), and the deploy replies that it sends, to ATTO_TRACE_OUT. See trace.rs.
 *
 * A file operation is written down after it succeeded, a reply before it is sent. */
#define _GNU_SOURCE
#define _DARWIN_C_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <pthread.h>
#include <stdarg.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/uio.h>
#include <unistd.h>

#define FDS 65536
enum { OTHER, FILE_IN_STORE, STORE_ITSELF };
static struct { uint64_t inode; unsigned char kind, synchronous; } fds[FDS];
static int out = -1, store = -1;
static struct stat store_stat;
static pthread_mutex_t lock = PTHREAD_MUTEX_INITIALIZER;

#ifdef __APPLE__
#define REAL(name) name
#define HOOK(name) hook_##name
#define INTERPOSE_AS(name, hook) \
    __attribute__((used, section("__DATA,__interpose"))) static const struct { const void *to, *from; } \
        interpose_##name = {(const void*)hook, (const void*)name};
#define INTERPOSE(name) INTERPOSE_AS(name, hook_##name)
/* Most system calls have a second name, which .NET uses. */
#define INTERPOSE_BOTH(name) \
    INTERPOSE(name) \
    extern void name##_nocancel(void) __asm("_" #name "$NOCANCEL"); \
    INTERPOSE_AS(name##_nocancel, hook_##name)
#else
#include <sys/syscall.h>
#define HOOK(name) name
#define REAL(name) real_##name
static int real_openat(int d, const char* p, int f, mode_t m) { return (int)syscall(SYS_openat, d, p, f, m); }
static ssize_t real_write(int fd, const void* p, size_t n) { return syscall(SYS_write, fd, p, n); }
static ssize_t real_pwrite(int fd, const void* p, size_t n, off_t at) { return syscall(SYS_pwrite64, fd, p, n, at); }
static int real_ftruncate(int fd, off_t n) { return (int)syscall(SYS_ftruncate, fd, n); }
static int real_fsync(int fd) { return (int)syscall(SYS_fsync, fd); }
static int real_close(int fd) { return (int)syscall(SYS_close, fd); }
static int real_renameat(int a, const char* p, int b, const char* q) { return (int)syscall(SYS_renameat2, a, p, b, q, 0); }
static int real_unlinkat(int d, const char* p, int f) { return (int)syscall(SYS_unlinkat, d, p, f); }
static ssize_t real_send(int fd, const void* p, size_t n, int f) { return syscall(SYS_sendto, fd, p, n, f, NULL, 0); }
static ssize_t real_sendmsg(int fd, const struct msghdr* m, int f) { return syscall(SYS_sendmsg, fd, m, f); }
#endif

static void stop(const char* why) {
    fprintf(stderr, "atto-deploy-crash: %s: %s\n", why, strerror(errno));
    _exit(99);
}

__attribute__((constructor)) static void begin(void) {
    const char* const path = getenv("ATTO_TRACE_STORE");
    const char* const to = getenv("ATTO_TRACE_OUT");
    if (!path || !to) return;
    store = REAL(openat)(AT_FDCWD, path, O_RDONLY | O_DIRECTORY | O_CLOEXEC, 0);
    if (store < 0 || fstat(store, &store_stat) != 0) stop("the store");
    out = REAL(openat)(AT_FDCWD, to, O_WRONLY | O_CREAT | O_APPEND | O_CLOEXEC, 0600);
    if (out < 0) stop("the trace");
    /* A program that this one starts is not part of the trace. */
    unsetenv("ATTO_TRACE_STORE");
}

static void note(char kind, uint64_t inode, uint64_t at, const char* name, const char* name2, const void* data, size_t size) {
    if (out < 0) return;
    const int saved = errno;
    char head[1 + 8 * 5];
    const uint64_t numbers[5] = {inode, at, name ? strlen(name) : 0, name2 ? strlen(name2) : 0, size};
    head[0] = kind;
    memcpy(head + 1, numbers, sizeof numbers);
    const struct iovec parts[4] = {{head, sizeof head}, {(void*)name, numbers[2]}, {(void*)name2, numbers[3]}, {(void*)data, size}};
    pthread_mutex_lock(&lock);
    for (int i = 0; i < 4; ++i)
        for (size_t done = 0; done < parts[i].iov_len;) {
            const ssize_t n = REAL(write)(out, (const char*)parts[i].iov_base + done, parts[i].iov_len - done);
            if (n < 0 && errno == EINTR) continue;
            if (n <= 0) stop("the trace");
            done += (size_t)n;
        }
    pthread_mutex_unlock(&lock);
    errno = saved;
}

static int is_store(const struct stat* s) { return s->st_ino == store_stat.st_ino && s->st_dev == store_stat.st_dev; }

/* The name of a path inside the store, or NULL for any other path. */
static const char* inside(int dir, const char* path) {
    struct stat s;
    char parent[PATH_MAX];
    if (out < 0 || !path) return NULL;
    const int saved = errno;
    const char* const slash = strrchr(path, '/');
    const char* const name = slash ? slash + 1 : path;
    size_t n = slash ? (size_t)(slash - path) : 0;
    if (slash && n == 0) n = 1;
    if (n >= sizeof parent) return NULL;
    memcpy(parent, slash ? path : ".", slash ? n : 1);
    parent[slash ? n : 1] = '\0';
    const int found = *name && strcmp(name, ".") != 0 && fstatat(dir, parent, &s, 0) == 0 && is_store(&s);
    errno = saved;
    return found ? name : NULL;
}

static int opened(int dir, const char* path, int flags, mode_t mode) {
    struct stat s;
    const char* const name = inside(dir, path);
    const int saved = errno;
    const int existed = name && fstatat(store, name, &s, AT_SYMLINK_NOFOLLOW) == 0;
    errno = saved;
    const int fd = REAL(openat)(dir, path, flags, mode);
    if (fd < 0 || fd >= FDS || out < 0) return fd;
    fds[fd].kind = OTHER;
    if (fstat(fd, &s) != 0) stop("fstat");
    if (is_store(&s)) fds[fd].kind = STORE_ITSELF;
    if (!name || !S_ISREG(s.st_mode)) return fd;
    fds[fd].inode = s.st_ino;
    fds[fd].synchronous = (flags & (O_SYNC | O_DSYNC)) != 0;
    fds[fd].kind = FILE_IN_STORE;
    if (!existed) note('C', s.st_ino, 0, name, NULL, NULL, 0);
    else if ((flags & O_ACCMODE) != O_RDONLY) note('O', s.st_ino, 0, name, NULL, NULL, 0);
    if (existed && (flags & O_TRUNC)) note('T', s.st_ino, 0, NULL, NULL, NULL, 0);
    return fd;
}

static int kind_of(int fd) { return fd >= 0 && fd < FDS ? fds[fd].kind : OTHER; }

static void written(int fd, off_t at, const void* data, ssize_t n) {
    if (n <= 0) return;
    note('W', fds[fd].inode, (uint64_t)at, NULL, NULL, data, (size_t)n);
    if (fds[fd].synchronous) note('S', fds[fd].inode, 0, NULL, NULL, NULL, 0);
}

static void synced(int fd) {
    if (kind_of(fd) == FILE_IN_STORE) note('S', fds[fd].inode, 0, NULL, NULL, NULL, 0);
    else if (kind_of(fd) == STORE_ITSELF) note('D', 0, 0, NULL, NULL, NULL, 0);
}

static void replied(const void* data, size_t n) {
    static const char start[] = "atto-deploy-control/1\t";
    if (n >= sizeof start && memcmp(data, start, sizeof start - 1) == 0) note('P', 0, 0, NULL, NULL, data, n);
}

static mode_t mode_of(int flags, va_list* rest) { return flags & O_CREAT ? (mode_t)va_arg(*rest, int) : 0; }

int HOOK(open)(const char* path, int flags, ...) {
    va_list rest;
    va_start(rest, flags);
    const mode_t mode = mode_of(flags, &rest);
    va_end(rest);
    return opened(AT_FDCWD, path, flags, mode);
}
int HOOK(openat)(int dir, const char* path, int flags, ...) {
    va_list rest;
    va_start(rest, flags);
    const mode_t mode = mode_of(flags, &rest);
    va_end(rest);
    return opened(dir, path, flags, mode);
}
ssize_t HOOK(write)(int fd, const void* data, size_t size) {
    const int mine = kind_of(fd) == FILE_IN_STORE;
    const off_t at = mine ? lseek(fd, 0, SEEK_CUR) : 0;
    if (!mine && out >= 0) replied(data, size);
    const ssize_t n = REAL(write)(fd, data, size);
    if (mine) written(fd, at, data, n);
    return n;
}
ssize_t HOOK(pwrite)(int fd, const void* data, size_t size, off_t at) {
    const ssize_t n = REAL(pwrite)(fd, data, size, at);
    if (kind_of(fd) == FILE_IN_STORE) written(fd, at, data, n);
    return n;
}
int HOOK(ftruncate)(int fd, off_t size) {
    const int r = REAL(ftruncate)(fd, size);
    if (r == 0 && kind_of(fd) == FILE_IN_STORE) note('T', fds[fd].inode, (uint64_t)size, NULL, NULL, NULL, 0);
    return r;
}
int HOOK(fsync)(int fd) {
    const int r = REAL(fsync)(fd);
    if (r == 0) synced(fd);
    return r;
}
int HOOK(close)(int fd) {
    if (fd >= 0 && fd < FDS) fds[fd].kind = OTHER;
    return REAL(close)(fd);
}
int HOOK(renameat)(int from_dir, const char* from, int to_dir, const char* to) {
    const char *const a = inside(from_dir, from), *const b = inside(to_dir, to);
    const int r = REAL(renameat)(from_dir, from, to_dir, to);
    if (r == 0 && a && b) note('R', 0, 0, a, b, NULL, 0);
    else if (r == 0 && (a || b)) { errno = EXDEV; stop("a file moved into or out of the store"); }
    return r;
}
int HOOK(unlinkat)(int dir, const char* path, int flags) {
    const char* const name = inside(dir, path);
    const int r = REAL(unlinkat)(dir, path, flags);
    if (r == 0 && name) note('U', 0, 0, name, NULL, NULL, 0);
    return r;
}
int HOOK(rename)(const char* from, const char* to) { return HOOK(renameat)(AT_FDCWD, from, AT_FDCWD, to); }
int HOOK(unlink)(const char* path) { return HOOK(unlinkat)(AT_FDCWD, path, 0); }
ssize_t HOOK(send)(int fd, const void* data, size_t size, int flags) {
    if (out >= 0) replied(data, size);
    return REAL(send)(fd, data, size, flags);
}
ssize_t HOOK(sendmsg)(int fd, const struct msghdr* m, int flags) {
    if (out >= 0 && m && m->msg_iovlen > 0) replied(m->msg_iov[0].iov_base, m->msg_iov[0].iov_len);
    return REAL(sendmsg)(fd, m, flags);
}

#ifdef __APPLE__
/* The full flush of macOS. Other commands pass their one argument on. */
static int hook_fcntl(int fd, int command, ...) {
    va_list rest;
    va_start(rest, command);
    void* const argument = va_arg(rest, void*);
    va_end(rest);
    const int r = fcntl(fd, command, argument);
    if (command == F_FULLFSYNC && r != -1) synced(fd);
    return r;
}
INTERPOSE_BOTH(open) INTERPOSE_BOTH(openat) INTERPOSE_BOTH(write) INTERPOSE_BOTH(pwrite) INTERPOSE_BOTH(fsync)
INTERPOSE_BOTH(close) INTERPOSE_BOTH(send) INTERPOSE_BOTH(sendmsg) INTERPOSE_BOTH(fcntl)
INTERPOSE(ftruncate) INTERPOSE(rename) INTERPOSE(renameat) INTERPOSE(unlink) INTERPOSE(unlinkat)
#else
/* Programs built for large files use these names for the same functions. */
#define SAME(name) __attribute__((alias(#name)))
int open64(const char* path, int flags, ...) SAME(open);
int openat64(int dir, const char* path, int flags, ...) SAME(openat);
ssize_t pwrite64(int fd, const void* data, size_t size, off_t at) SAME(pwrite);
int ftruncate64(int fd, off_t size) SAME(ftruncate);
int fdatasync(int fd) { return fsync(fd); }
#endif
