// LD_PRELOAD shim: after a successful posix_spawn/posix_spawnp of a signals.rs
// "jobs" stub (argv contains "while :; do sleep 0.1"), sleep in the PARENT so the
// child runs (writes its pid file) while Child::spawn has not yet registered it.
// SPAWNDELAY_MS: delay; SPAWNDELAY_P: percent of stubs delayed (default 100);
// SPAWNDELAY_LOG: append one line per delayed spawn.
#define _GNU_SOURCE
#include <dlfcn.h>
#include <spawn.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>
#include <fcntl.h>

typedef int (*spawn_fn)(pid_t *, const char *, const posix_spawn_file_actions_t *,
                        const posix_spawnattr_t *, char *const[], char *const[]);

static void maybe_delay(pid_t pid, char *const argv[]) {
    const char *ms = getenv("SPAWNDELAY_MS");
    if (!ms) return;
    int stub = 0;
    for (int i = 0; argv && argv[i]; i++)
        if (strstr(argv[i], "while :; do sleep 0.1")) stub = 1;
    if (!stub) return;
    const char *p = getenv("SPAWNDELAY_P");
    int pct = p ? atoi(p) : 100;
    unsigned seed = (unsigned)pid ^ (unsigned)time(NULL) ^ (unsigned)getpid();
    if ((int)(rand_r(&seed) % 100) >= pct) return;
    const char *log = getenv("SPAWNDELAY_LOG");
    if (log) {
        int fd = open(log, O_WRONLY | O_APPEND | O_CREAT, 0644);
        if (fd >= 0) { dprintf(fd, "delay pid %d\n", pid); close(fd); }
    }
    usleep((useconds_t)atoi(ms) * 1000);
}

int posix_spawnp(pid_t *pid, const char *file, const posix_spawn_file_actions_t *fa,
                 const posix_spawnattr_t *at, char *const argv[], char *const envp[]) {
    static spawn_fn real;
    if (!real) real = (spawn_fn)dlsym(RTLD_NEXT, "posix_spawnp");
    int r = real(pid, file, fa, at, argv, envp);
    if (r == 0) maybe_delay(*pid, argv);
    return r;
}

int posix_spawn(pid_t *pid, const char *path, const posix_spawn_file_actions_t *fa,
                const posix_spawnattr_t *at, char *const argv[], char *const envp[]) {
    static spawn_fn real;
    if (!real) real = (spawn_fn)dlsym(RTLD_NEXT, "posix_spawn");
    int r = real(pid, path, fa, at, argv, envp);
    if (r == 0) maybe_delay(*pid, argv);
    return r;
}
