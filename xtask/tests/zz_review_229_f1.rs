//! Review-229 probe (not for merge): deterministic reproduction of F1, the
//! `xtask` SIGTERM scratch race, through an `LD_PRELOAD` delay shim that
//! models preemption at the two racing points.
//!
//! - `capture`: the worker stalls between creating `job-0.stdout` and
//!   `job-0.stderr`; the signal cleanup's final `rmdir` of the scratch dir is
//!   slow, and the worker's own `remove_file` is slower. Before the fix the
//!   cleanup removes the directory while the worker creates a capture file in
//!   it (`ENOTEMPTY`, swallowed), and `xtask-ci-out-*` survives.
//! - `mkdir`: `mkdir` of the scratch dir returns late, so the signal lands
//!   after the directory exists and before it is registered. Before the fix
//!   the cleanup sees nothing to remove, and the directory survives.

mod common;

use common::Fixture;
use slip_exec::jobserver::Pool;
use std::os::unix::process::ExitStatusExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use xtask::test_runner::{self, BinarySpec, RunOptions};

const SHIM: &str = r#"
#define _GNU_SOURCE
#include <dlfcn.h>
#include <fcntl.h>
#include <stdarg.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>
#include <sys/stat.h>

static void hold_ms(long ms) {
    struct timespec now, end;
    clock_gettime(CLOCK_MONOTONIC, &end);
    end.tv_sec += ms / 1000;
    end.tv_nsec += (ms % 1000) * 1000000L;
    if (end.tv_nsec >= 1000000000L) { end.tv_sec += 1; end.tv_nsec -= 1000000000L; }
    for (;;) {
        clock_gettime(CLOCK_MONOTONIC, &now);
        if (now.tv_sec > end.tv_sec || (now.tv_sec == end.tv_sec && now.tv_nsec >= end.tv_nsec)) return;
        struct timespec d = { 0, 5000000L };
        nanosleep(&d, 0);
    }
}

static int mode_is(const char *m) {
    const char *v = getenv("ZZ229_SHIM");
    return v && strcmp(v, m) == 0;
}

static int is_capture(const char *p, const char *ext) {
    if (!p || !strstr(p, "xtask-ci-out-")) return 0;
    size_t n = strlen(p), e = strlen(ext);
    return n >= e && strcmp(p + n - e, ext) == 0;
}

typedef int (*open_fn)(const char *, int, ...);

static int do_open(const char *sym, const char *p, int flags, mode_t mode) {
    open_fn real = (open_fn)dlsym(RTLD_NEXT, sym);
    int fd = real(p, flags, mode);
    if (mode_is("capture") && (flags & O_CREAT) && is_capture(p, "/job-0.stdout")) hold_ms(1500);
    return fd;
}

int open64(const char *p, int flags, ...) {
    mode_t mode = 0;
    if (flags & O_CREAT) { va_list ap; va_start(ap, flags); mode = va_arg(ap, int); va_end(ap); }
    return do_open("open64", p, flags, mode);
}

int open(const char *p, int flags, ...) {
    mode_t mode = 0;
    if (flags & O_CREAT) { va_list ap; va_start(ap, flags); mode = va_arg(ap, int); va_end(ap); }
    return do_open("open", p, flags, mode);
}

int unlinkat(int fd, const char *p, int flags) {
    int (*real)(int, const char *, int) = dlsym(RTLD_NEXT, "unlinkat");
    if (mode_is("capture") && (flags & AT_REMOVEDIR) && p && strstr(p, "xtask-ci-out-")) hold_ms(3000);
    return real(fd, p, flags);
}

int unlink(const char *p) {
    int (*real)(const char *) = dlsym(RTLD_NEXT, "unlink");
    if (mode_is("capture") && p && strstr(p, "xtask-ci-out-") && strstr(p, "/job-")) hold_ms(10000);
    return real(p);
}

int mkdir(const char *p, mode_t mode) {
    int (*real)(const char *, mode_t) = dlsym(RTLD_NEXT, "mkdir");
    int r = real(p, mode);
    if (mode_is("mkdir") && p && strstr(p, "xtask-ci-out-")) hold_ms(2000);
    return r;
}
"#;

const MODE_ENV: &str = "ZZ229_PROBE_MODE";
const DIR_ENV: &str = "ZZ229_PROBE_DIR";

/// Re-executed probe: one `/bin/true` job, scratch under `ZZ229_PROBE_DIR`.
#[test]
fn zz_review_229_probe_entry() {
    let (Ok(_mode), Some(dir)) = (std::env::var(MODE_ENV), std::env::var_os(DIR_ENV)) else {
        return;
    };
    let dir = PathBuf::from(dir);
    let spec = BinarySpec {
        name: "job".to_owned(),
        timing_key: "pkg::test::job".to_owned(),
        display_path: "tests/job.rs".to_owned(),
        target_key: None,
        executable: PathBuf::from("/bin/true"),
        args: Vec::new(),
        cwd: None,
        env: Vec::new(),
        env_remove: Vec::new(),
    };
    let mut out = Vec::new();
    let mut opts = RunOptions::new(1, None);
    opts.scratch_base = Some(&dir);
    let _ = test_runner::run_binaries_with_options(vec![spec], &Pool::none(), &opts, &mut out);
}

fn build_shim(f: &Fixture) -> PathBuf {
    f.write("shim.c", SHIM);
    let so = f.path("shim.so");
    let st = Command::new("cc")
        .args(["-shared", "-fPIC", "-O1", "-o"])
        .arg(&so)
        .arg(f.path("shim.c"))
        .arg("-ldl")
        .status()
        .unwrap();
    assert!(st.success(), "cc shim");
    so
}

fn find(dir: &Path, pred: &dyn Fn(&Path) -> bool) -> bool {
    let Ok(rd) = std::fs::read_dir(dir) else { return false };
    rd.flatten().any(|e| {
        let p = e.path();
        pred(&p) || (p.is_dir() && find(&p, pred))
    })
}

fn listing(dir: &Path) -> Vec<String> {
    let mut v = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            v.push(p.display().to_string());
            if p.is_dir() {
                v.extend(listing(&p));
            }
        }
    }
    v
}

fn run_case(mode: &str, trigger: &dyn Fn(&Path) -> bool) {
    let f = Fixture::empty(&format!("zz229-{mode}"));
    let so = build_shim(&f);
    let scratch = f.path("scratch");
    std::fs::create_dir_all(&scratch).unwrap();
    let exe = std::env::current_exe().unwrap();
    let mut child = Command::new(&exe)
        .args(["--exact", "zz_review_229_probe_entry", "--nocapture"])
        .env(MODE_ENV, mode)
        .env(DIR_ENV, &scratch)
        .env("ZZ229_SHIM", mode)
        .env("LD_PRELOAD", &so)
        .env_remove("MAKEFLAGS")
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(60);
    while !find(&scratch, trigger) {
        if let Some(st) = child.try_wait().unwrap() {
            panic!("{mode}: probe exited before the trigger: {st}");
        }
        assert!(Instant::now() < deadline, "{mode}: trigger never seen");
        std::thread::sleep(Duration::from_millis(2));
    }
    let ok = Command::new("kill").args(["-TERM", &child.id().to_string()]).status().unwrap();
    assert!(ok.success());
    let st = child.wait().unwrap();
    assert_eq!(st.signal(), Some(15), "{mode}: {st:?}");
    let left = listing(&scratch);
    assert!(left.is_empty(), "{mode}: scratch left behind after SIGTERM: {left:?}");
}

/// F1 (capture files vs signal cleanup).
#[test]
fn zz_review_229_f1_capture_vs_cleanup() {
    run_case("capture", &|p| p.file_name().is_some_and(|n| n == "job-0.stdout"));
}

/// F1 (dir created before registration).
#[test]
fn zz_review_229_f1_mkdir_vs_registration() {
    run_case("mkdir", &|p| {
        p.is_dir() && p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("xtask-ci-out-"))
    });
}
