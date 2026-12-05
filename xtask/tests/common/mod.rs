//! Fixture trees for the xtask tests: a minimal Slip-shaped repository that
//! every lint passes, made in a fresh directory under the system temporary
//! directory and removed on drop.

#![allow(dead_code)]

#[path = "../../../tests/common/executable.rs"]
mod executable;

#[allow(unused_imports, reason = "fixture binaries import the operations they need")]
pub use executable::{copy_executable, write_executable, write_new_executable};

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT: AtomicUsize = AtomicUsize::new(0);

pub struct Fixture {
    pub root: PathBuf,
}

/// The files of the passing fixture.
pub const BASE: &[(&str, &str)] = &[
    (
        "Cargo.toml",
        "[workspace]\nmembers = [\n  \"crates/*\", # all crates\n  \"xtask\",\n]\n\
         exclude = [\"kiln\"]\n\n[workspace.dependencies]\n\
         kiln_ast = { path = \"kiln/crates/kiln_ast\" }\n\
         slip_kiln = { path = \"crates/slip_kiln\" }\n",
    ),
    (
        "crates/slip_kiln/Cargo.toml",
        "[package]\nname = \"slip_kiln\"\n\n[dependencies]\nslip_model.workspace = true\n\
         kiln_ast.workspace = true\n",
    ),
    ("crates/slip_kiln/src/lib.rs", "//! Adapter.\n\n#![forbid(unsafe_code)]\n"),
    (
        "crates/slip_digest/Cargo.toml",
        "[package]\nname = \"slip_digest\"\n\n[dependencies]\nslip_kiln = { workspace = true }\n",
    ),
    ("crates/slip_digest/src/lib.rs", "#![forbid(unsafe_code)]\n"),
    (
        "crates/slip_model/Cargo.toml",
        "[package]\nname = \"slip_model\"\n\n[dependencies]\n\n[dev-dependencies]\n",
    ),
    ("crates/slip_model/src/lib.rs", "#![forbid(unsafe_code)]\npub mod x;\n"),
    ("crates/slip_model/src/x.rs", "// not a crate root\n"),
    ("crates/slip_model/src/bin/tool.rs", "#![forbid(unsafe_code)]\nfn main() {}\n"),
    (
        "crates/slip_cdb/Cargo.toml",
        "[package]\nname = \"slip_cdb\"\n\n[dependencies.slip_model]\nworkspace = true\n",
    ),
    ("crates/slip_cdb/src/lib.rs", "#![forbid(unsafe_code)]\n"),
    ("xtask/Cargo.toml", "[package]\nname = \"xtask\"\n\n[dependencies]\n"),
    ("xtask/src/main.rs", "#![forbid(unsafe_code)]\nfn main() {}\n"),
    (
        "Cargo.lock",
        "version = 4\n\n[[package]]\nname = \"hashbrown\"\nversion = \"0.15.5\"\n\
         source = \"registry+https://github.com/rust-lang/crates.io-index\"\n\n\
         [[package]]\nname = \"signal-hook\"\nversion = \"0.3.18\"\n\
         source = \"registry+https://github.com/rust-lang/crates.io-index\"\n\n\
         [[package]]\nname = \"slip_model\"\nversion = \"0.0.0\"\n",
    ),
    (
        "kiln/Cargo.lock",
        "version = 4\n\n[[package]]\nname = \"hashbrown\"\nversion = \"0.15.5\"\n\
         source = \"registry+https://github.com/rust-lang/crates.io-index\"\n",
    ),
    (
        "spec/README.md",
        "# Specs\n\n## Index\n\n| Spec | Defines | Status |\n|---|---|---|\n\
         | [model.md](model.md) | The model | draft |\n\
         | digest.md | The digest | not written (M1) |\n\n## Conventions\n\n\
         | Not | the index |\n|---|---|\n| x.md | nonsense |\n",
    ),
    ("spec/model.md", "# model\n\n## 1. Things\n\n## Tests\n\n## Open questions\n"),
    ("spec/landed/model/WP-001.md", "# WP-001 — Wire encoding\n\nText.\n"),
    (
        "docs/wp/WP-001.md",
        "# WP-001 — slip_model: wire\n\n- Status: done\n- Milestone: M0\n- Track: A\n\
         - Needs: none\n- Size: M\n- Parallel with: WP-002\n\n## Scope\n",
    ),
    (
        "docs/wp/WP-002.md",
        "# WP-002 — slip_cdb: split\n\n- Status: todo\n- Milestone: M0\n- Track: D\n\
         - Needs: WP-001\n- Size: S\n\n## Scope\n",
    ),
    ("docs/wp/README.md", "# Work packages\n\nNot a work package: [WP-001](WP-001.md).\n"),
    (
        "README.md",
        "# Slip\n\n[specs](spec/README.md), [wp](docs/wp/), [web](https://example.org/x),\n\
         `[code](nowhere.md)`, [anchor](#slip), [m](mailto:a@b.c), ![i](spec/model.md \"t\")\n\
         \n```\n[fenced](nowhere.md)\n```\n\n[ref]: docs/wp/README.md\n",
    ),
    (
        "docs/notes.md",
        "See [the model](../spec/model.md#tests) and [<wp>](<wp/WP-001.md>).\n\
         The rule names `/home/`, `/Users/`, `/root/` and `/Volumes/` bare; a/root/b and \
         <sysroot>/root/x are not local.\n",
    ),
];

impl Fixture {
    /// The passing fixture, in a new directory.
    pub fn new(tag: &str) -> Fixture {
        let f = Fixture::empty(tag);
        for (path, text) in BASE {
            f.write(path, text);
        }
        f
    }

    /// An empty new directory, under `$SLIP_TEST_ROOT/xtask` when
    /// `SLIP_TEST_ROOT` is set and absolute (else `std::env::temp_dir()`).
    pub fn empty(tag: &str) -> Fixture {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let base = std::env::var_os("SLIP_TEST_ROOT")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .map_or_else(std::env::temp_dir, |p| p.join("xtask"));
        let root = base.join(format!("slip-xtask-{tag}-{}-{n}", std::process::id()));
        if root.exists() {
            std::fs::remove_dir_all(&root).unwrap();
        }
        std::fs::create_dir_all(&root).unwrap();
        Fixture { root }
    }

    pub fn write(&self, rel: &str, text: &str) {
        let p = self.root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    pub fn remove(&self, rel: &str) {
        std::fs::remove_file(self.root.join(rel)).unwrap();
    }

    pub fn path(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// The four probe flag sets of Design 257r D4, in the order `slip toolchain
/// --json` reports its search table.
pub const PROBE_FLAGS: [&[&str]; 4] =
    [&[], &["-nobuiltininc"], &["-stdlib=libc++"], &["-stdlib=libc++", "-nobuiltininc"]];

/// The `#include <...>` lists the corpus tests' stand-in clangs report for an
/// identity probe (one per [`PROBE_FLAGS`] entry; `-nobuiltininc` removes the
/// one builtin directory), and their stand-in `slip toolchain --json` reports
/// as Kiln's, so the judges' full identity check (WP-283 fix round 1, WA-1)
/// passes against a stand-in exactly when it reports these.
pub const STANDIN_ANGLED: [&[&str]; 4] = [
    &["/opt/fake-std", "/opt/fake-res/include", "/opt/fake-sys"],
    &["/opt/fake-std", "/opt/fake-sys"],
    &["/opt/fake-llvm/include/c++/v1", "/opt/fake-res/include", "/opt/fake-sys"],
    &["/opt/fake-llvm/include/c++/v1", "/opt/fake-sys"],
];

fn search_json(angled: &[Vec<String>]) -> String {
    use slip_model::json::{self, Value};
    let strs = |v: &[String]| Value::Array(v.iter().cloned().map(Value::Str).collect());
    let table = PROBE_FLAGS
        .iter()
        .zip(angled)
        .map(|(flags, angled)| {
            let flags: Vec<String> = flags.iter().map(|s| (*s).to_owned()).collect();
            Value::Object(vec![
                ("flags".to_owned(), strs(&flags)),
                ("quote".to_owned(), Value::Array(Vec::new())),
                ("angled".to_owned(), strs(angled)),
            ])
        })
        .collect();
    json::write_compact(&Value::Array(table)).unwrap()
}

/// [`STANDIN_ANGLED`] as the `search` array of `slip toolchain --json`.
pub fn standin_search_json() -> String {
    let angled: Vec<Vec<String>> =
        STANDIN_ANGLED.iter().map(|l| l.iter().map(|s| (*s).to_owned()).collect()).collect();
    search_json(&angled)
}

/// What a stand-in clang prints on standard error after `InstalledDir:` for
/// an identity probe with (`libcxx`, `nobuiltin`): the search lists of
/// [`STANDIN_ANGLED`] in clang's `-v` shape.
pub fn standin_probe_report(libcxx: bool, nobuiltin: bool) -> String {
    let list = STANDIN_ANGLED[usize::from(libcxx) * 2 + usize::from(nobuiltin)];
    let mut out =
        String::from("#include \"...\" search starts here:\n#include <...> search starts here:\n");
    for dir in list {
        out.push(' ');
        out.push_str(dir);
        out.push('\n');
    }
    out.push_str("End of search list.\n");
    out
}

/// A `sh` fragment printing [`standin_probe_report`] on standard error for
/// the shell variables `$libcxx` and `$nobuiltin` (empty or `1`).
pub fn standin_probe_sh() -> String {
    use std::fmt::Write as _;
    let mut out = String::from("case \"${libcxx:-0}${nobuiltin:-0}\" in\n");
    for (key, libcxx, nobuiltin) in
        [("00", false, false), ("01", false, true), ("10", true, false), ("11", true, true)]
    {
        let report = standin_probe_report(libcxx, nobuiltin);
        let _ = writeln!(out, "  {key}) printf '%s' '{report}' >&2 ;;");
    }
    out.push_str("esac\n");
    out
}

/// The real search table of the clang at `clang` (its own `-v` lists, probed
/// as the judges probe it), as the `search` array of `slip toolchain --json`:
/// what a stand-in `slip` reports as Kiln's when a test's judge is the real
/// clang (the gate's preflight holds Kiln's and clang's lists equal on the
/// host). Probed once per driver per test process.
pub fn real_search_json(clang: &Path) -> String {
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<Vec<(PathBuf, String)>>> = OnceLock::new();
    let key = std::fs::canonicalize(clang).unwrap();
    let mut cache = CACHE.get_or_init(|| Mutex::new(Vec::new())).lock().unwrap();
    if let Some((_, json)) = cache.iter().find(|(k, _)| *k == key) {
        return json.clone();
    }
    let tc = xtask::ci::KilnToolchain {
        target: String::new(),
        kiln_pin: "000000000".to_owned(),
        clang_compat: 19,
        llvm_dir: None,
        llvm_major: Some(19),
        clangxx: Some(key.clone()),
        libcxx_include_base: None,
        libcxx_include_dirs: Vec::new(),
        gcc: None,
        libstdcxx_include_dirs: Vec::new(),
        resource_dir: PathBuf::new(),
        search: Vec::new(),
    };
    let work = Fixture::empty("real-search");
    let info = xtask::ci::probe_oracle(&key, &tc, work.root());
    let search = info.oracle_search.unwrap_or_else(|| {
        panic!("cannot probe {}'s search lists: {:?}", key.display(), info.oracle_probe_error)
    });
    let angled: Vec<Vec<String>> =
        search.iter().map(|s| s.angled.iter().map(|p| p.display().to_string()).collect()).collect();
    let json = search_json(&angled);
    cache.push((key, json.clone()));
    json
}
