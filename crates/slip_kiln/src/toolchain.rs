//! Host toolchain selection reported by Kiln (`kiln_driver::toolchain::Toolchain`)
//! and header search lists recorded by Kiln's own parse entry
//! (`parse_observer_with`, `LookupLog`).
//!
//! Exposes Kiln's own host toolchain resolution without leaking any Kiln types
//! across the `slip_kiln` boundary (`spec/harness.md` §3 `kiln-boundary`,
//! `docs/wp/WP-257.md`, Design 257r §3).

use std::fs::OpenOptions;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use kiln_driver::args::{Args, DEFAULT_CLANG_COMPAT, Lang};
use kiln_driver::compiler_identity::{CompilerFamily, identify_compiler};
use kiln_driver::env::Environment;
use kiln_driver::toolchain::{DEFAULT_GCC, StdLib, Target, Tool, Toolchain, gcc_major};
use kiln_pp::SearchDirOrigin;
use kiln_source::WorkDir;
use slip_model::hash::content_digest;
use slip_model::{Command, Digest, FileRef, Language, Observer, Origin, Phase};

use crate::{ParseOptions, parse_observer_with};

/// The four C++ probe flag sets compared between Kiln and the clang oracle
/// (Design 257r §2 D4, §3).
pub const PROBE_FLAG_SETS: &[&[&str]] =
    &[&[], &["-nobuiltininc"], &["-stdlib=libc++"], &["-stdlib=libc++", "-nobuiltininc"]];

/// The GCC installation Kiln selected (`kiln_driver::toolchain::GccInstall`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GccInstallInfo {
    /// `<prefix>/lib/gcc/<triple>/<version>`.
    pub path: String,
    /// Installation triple (e.g. `aarch64-linux-gnu`).
    pub triple: String,
    /// Version directory name (e.g. `14`).
    pub version: String,
}

/// Realized header search list for one probe flag set, taken verbatim from
/// Kiln's lookup log (`LookupLog::list` split at `LookupLog::angled_start`,
/// Design 257r §3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchProbe {
    /// Probe flags passed between `clang++` and `-x c++ <empty>`.
    pub flags: Vec<String>,
    /// `"..."` quote search directories (`list[..angled_start]`), as Kiln's log
    /// spells them.
    pub quote: Vec<String>,
    /// `<...>` angled/system search directories (`list[angled_start..]`), as
    /// Kiln's log spells them.
    pub angled: Vec<String>,
}

/// The host toolchain Kiln selected for C++ parsing (`kiln_driver::toolchain::Toolchain`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostToolchain {
    /// Normalized host target triple (e.g. `aarch64-unknown-linux-gnu`).
    pub target: String,
    /// The 9-hex-digit commit pin of the `kiln` submodule linked into this
    /// `slip` build (`crate::kiln_pin()`).
    pub kiln_pin: String,
    /// Kiln's default `-fclang-compat` major version (`DEFAULT_CLANG_COMPAT`).
    pub clang_compat: u32,
    /// Selected LLVM installation prefix (`Toolchain::llvm_dir()`), if found.
    pub llvm_dir: Option<String>,
    /// Selected LLVM installation's major version (`Toolchain::llvm_major()`),
    /// present only when `llvm_dir` is `Some`.
    pub llvm_major: Option<u32>,
    /// `clang++` driver of Kiln's selected LLVM installation
    /// (`Toolchain::find_tool(Tool::Linker)`, ledger row 101), or `None` when
    /// Kiln selected no LLVM installation.
    pub clangxx: Option<String>,
    /// Selected libc++ include base (`<base>/c++/v1`) from Kiln WP-4157's
    /// `Toolchain::libcxx_include_base()` accessor (canonicalized when present
    /// on disk — not derived from `system_include_specs`), or `None` when Kiln
    /// found no libc++ headers.
    pub libcxx_include_base: Option<String>,
    /// Whole ordered list of existing libc++ include directories from Kiln
    /// WP-4157's `Toolchain::cxx_stdlib_dirs(StdLib::LibCxx)` accessor
    /// (including any per-target directory before `<base>/c++/v1`,
    /// canonicalized).
    pub libcxx_include_dirs: Vec<String>,
    /// Selected GCC installation (`Toolchain::gcc`), if found.
    pub gcc: Option<GccInstallInfo>,
    /// Whole ordered list of existing libstdc++ include directories from Kiln
    /// WP-4157's `Toolchain::cxx_stdlib_dirs(StdLib::LibStdCxx)` accessor
    /// (canonicalized).
    pub libstdcxx_include_dirs: Vec<String>,
    /// Selected resource directory (`Toolchain::resource_dir`).
    pub resource_dir: String,
    /// Realized lookup-log search lists for [`PROBE_FLAG_SETS`], in table order,
    /// parsed through [`parse_observer_with`] (Design 257r §3; ledger row 94).
    pub search: Vec<SearchProbe>,
}

struct ProbeDir(PathBuf);

impl ProbeDir {
    fn new(tag: &str) -> Result<Self, String> {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let n = SEQ.fetch_add(1, Ordering::Relaxed);
        let base = std::env::var_os("SLIP_TEST_ROOT")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("TMPDIR").filter(|v| !v.is_empty()).map(PathBuf::from))
            .unwrap_or_else(std::env::temp_dir);
        let dir = base.join(format!("slip-toolchain-probe-{}-{n}-{tag}", std::process::id()));
        std::fs::create_dir_all(&dir)
            .map_err(|e| format!("cannot create probe dir {}: {e}", dir.display()))?;
        let dir = slip_spelling::real_path(&dir).unwrap_or(dir);
        Ok(Self(dir))
    }
}

impl Drop for ProbeDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Parses an empty C++ file with `clang++ <flags...> -x c++ <empty>` through
/// [`parse_observer_with`] (`ParseOptions::lookups = true`) and returns Kiln's
/// lookup-log search list (`LookupLog::list` split at `LookupLog::angled_start`,
/// Design 257r §3).
fn probe_search_list(
    flags: &[&str],
    work_dir: &Path,
    empty_file: &Path,
) -> Result<SearchProbe, String> {
    let mut arguments: Vec<Vec<u8>> = Vec::with_capacity(flags.len() + 4);
    arguments.push(b"clang++".to_vec());
    for &flag in flags {
        arguments.push(flag.as_bytes().to_vec());
    }
    arguments.push(b"-x".to_vec());
    arguments.push(b"c++".to_vec());
    arguments.push(empty_file.to_string_lossy().as_bytes().to_vec());

    let dir_bytes = work_dir.to_string_lossy().as_bytes().to_vec();
    let file_bytes = empty_file.to_string_lossy().as_bytes().to_vec();
    let observer = Observer {
        id: Digest([0u8; 32]),
        command: Command { directory: dir_bytes, argv: arguments, env: Vec::new() },
        language: Language::Cxx,
        main: FileRef { path: file_bytes, size: 0, content: content_digest(b"") },
        cost_hint: 0,
        origins: vec![Origin { configuration: 0, entry: 0 }],
    };

    let (shard, lookups_opt) = parse_observer_with(
        &observer,
        Phase::Map,
        0,
        ParseOptions { lookups: true, ..ParseOptions::default() },
        |u| u.lookups().cloned(),
    )?;
    let Some(Some(lookups)) = lookups_opt else {
        return Err(format!(
            "Kiln lookup probe for flags {:?} produced no lookup log (status {:?}: {})",
            flags, shard.outcome.status, shard.outcome.message
        ));
    };
    let split = lookups.angled_start.min(lookups.list.len());
    Ok(SearchProbe {
        flags: flags.iter().map(|s| (*s).to_owned()).collect(),
        quote: lookups.list[..split].to_vec(),
        angled: lookups.list[split..].to_vec(),
    })
}

/// Runs the four probe parses of [`PROBE_FLAG_SETS`] in a fresh temporary
/// directory, returning their lookup-log search lists in table order.
fn probe_all_search_lists() -> Result<Vec<SearchProbe>, String> {
    let dir = ProbeDir::new("search")?;
    let empty_file = dir.0.join("empty.cpp");
    OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&empty_file)
        .map_err(|e| format!("cannot create {}: {e}", empty_file.display()))?;
    let mut out = Vec::with_capacity(PROBE_FLAG_SETS.len());
    for &flags in PROBE_FLAG_SETS {
        out.push(probe_search_list(flags, &dir.0, &empty_file)?);
    }
    Ok(out)
}

/// Resolves Kiln's host toolchain and lookup-log search lists in the current
/// process environment.
pub fn host_toolchain() -> Result<HostToolchain, String> {
    let search = probe_all_search_lists()?;
    Ok(from_kiln_toolchain(
        &Toolchain::new_in(Target::host(), None, None, None, &Environment::process()),
        search,
    ))
}

/// Whose C++ library headers the front end reads for one command
/// (`spec/landed/exec/WP-651.md` §6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CxxLibrary {
    /// Its first header directory (`<prefix>/include/c++/<version>`). `None`:
    /// the front end found none, or the command wants none.
    pub headers: Option<String>,
    /// Why the command's own compiler may read other headers.
    pub doubt: Option<CompilerDoubt>,
}

/// What the front end's identification of a command's program leaves open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompilerDoubt {
    /// It takes another GCC installation than the one that was read: a GCC of
    /// another prefix or major version, or a clang when the
    /// `KILN_DEFAULT_GCC` was read.
    OtherGcc,
    /// It is not known to be a GCC or a clang (a script, for example).
    NotRecognized,
    /// There is no such program on this machine.
    NotFound,
}

/// The C++ library of `command`, from the search list and the compiler
/// identity that Kiln's driver gives for it. No program runs but the
/// `KILN_DEFAULT_GCC` that Kiln was built with. A clang gives no doubt when Kiln
/// selected the GCC by clang's rule. Nor does a program that is not recognized
/// when its command names the GCC with `--gcc-toolchain` or `--gcc-install-dir`.
/// A GCC is compared in that case too: `--gcc-toolchain` takes the newest one
/// below the prefix.
///
/// `None`: the command is not UTF-8, or its directory cannot be entered.
pub fn cxx_library(command: &Command) -> Option<CxxLibrary> {
    /// How Kiln writes a directory of a GCC installation's prefix.
    const TO_PREFIX: &str = "/../../../..";
    let (argv0, rest) = crate::check::utf8_command(command).ok()?;
    let directory = WorkDir::at(Path::new(std::str::from_utf8(&command.directory).ok()?)).ok()?;
    let mut args =
        Args::parse_as(&crate::check::program(&argv0), &crate::check::front_end_line(&rest));
    args.resolve_work_dir(&directory);
    let list = kiln_driver::search_list(&args);
    let first = list.dirs().iter().find(|d| d.origin == SearchDirOrigin::CxxStdlib);
    let first = first.map(|d| d.path.as_str());
    let gcc = first.and_then(|d| d.split_once(&format!("{TO_PREFIX}/"))).map(|(gcc, _)| gcc);
    let headers = first.map(normalize_dir);

    let is_cxx = args.inputs.first().is_some_and(|i| args.input_lang(i) == Lang::Cxx);
    let unwanted = !is_cxx || args.nostdinc || args.nostdincxx || args.nostdlibinc;
    let named = args.gcc_toolchain.is_some() || args.gcc_install_dir.is_some();
    // A libc++ belongs to no GCC.
    if unwanted || (first.is_some() && gcc.is_none()) {
        return Some(CxxLibrary { headers, doubt: None });
    }
    let identity = args.compiler_identity(&directory, None);
    let doubt = match (identity.driver_real.value(), identity.family.value()) {
        (None, _) => (!named).then_some(CompilerDoubt::NotFound),
        // The `KILN_DEFAULT_GCC` takes the place of clang's rule.
        (_, Some(CompilerFamily::Clang)) if named => None,
        (_, Some(CompilerFamily::Clang)) => {
            gcc.and_then(default_gcc).map(|_| CompilerDoubt::OtherGcc)
        }
        (Some(real), _) if gcc.and_then(default_gcc).as_ref() == Some(real) => None,
        (Some(real), Some(CompilerFamily::Gcc)) => {
            let same = gcc.is_some_and(|gcc| {
                let prefix = PathBuf::from(normalize_dir(&format!("{gcc}{TO_PREFIX}")));
                let version = gcc.rsplit('/').next().map_or(0, gcc_major);
                real.parent().and_then(Path::parent) == Some(&prefix)
                    && identity.major.value().is_none_or(|major| *major == version)
            });
            (!same).then_some(CompilerDoubt::OtherGcc)
        }
        (Some(_), _) => (!named).then_some(CompilerDoubt::NotRecognized),
    };
    Some(CxxLibrary { headers, doubt })
}

/// The `KILN_DEFAULT_GCC` that Kiln was built with, when `installation` is
/// the one that this program gave.
fn default_gcc(installation: &str) -> Option<PathBuf> {
    let env = Environment::process();
    let program = identify_compiler(DEFAULT_GCC?, &WorkDir::process(), &env, None).driver_real;
    let tc = Toolchain::new_in(Target::host(), None, None, None, &env);
    let gave = tc.gcc_from_driver && tc.gcc.is_some_and(|gcc| gcc.path == installation);
    program.value().filter(|_| gave).cloned()
}

fn normalize_dir(path: &str) -> String {
    slip_spelling::real_path(Path::new(path))
        .map_or_else(|_| path.to_owned(), |p| p.to_string_lossy().into_owned())
}

fn from_kiln_toolchain(tc: &Toolchain, search: Vec<SearchProbe>) -> HostToolchain {
    let llvm_dir = tc.llvm_dir().map(|p| p.to_string_lossy().into_owned());
    let llvm_major = llvm_dir.as_ref().map(|_| tc.llvm_major());
    // Ledger row 101 (`docs/requests/kiln-workarounds.md`): `Tool::Linker` is
    // `<llvm>/bin/clang++` today; replace once Kiln KR-2 (`clang_driver()`) lands.
    let clangxx = tc.find_tool(Tool::Linker).map(|p| p.to_string_lossy().into_owned());
    let clang_compat = DEFAULT_CLANG_COMPAT.major();

    // Kiln WP-4157 (`89a60edbe`): read `libcxx_include_base()` and
    // `cxx_stdlib_dirs()` directly from Kiln. Note that Kiln's
    // `libcxx_include_base()` returns the parent directory holding `c++/v1`,
    // whereas Slip's `libcxx_include_base` is `<base>/c++/v1`.
    let libcxx_include_base =
        tc.libcxx_include_base().map(|base| normalize_dir(&format!("{base}/c++/v1")));
    let libcxx_include_dirs: Vec<String> = tc
        .cxx_stdlib_dirs(StdLib::LibCxx)
        .into_iter()
        .filter(|p| p.is_dir())
        .map(|p| normalize_dir(&p.to_string_lossy()))
        .collect();
    let libstdcxx_include_dirs: Vec<String> = tc
        .cxx_stdlib_dirs(StdLib::LibStdCxx)
        .into_iter()
        .filter(|p| p.is_dir())
        .map(|p| normalize_dir(&p.to_string_lossy()))
        .collect();

    let gcc = tc.gcc.as_ref().map(|g| GccInstallInfo {
        path: g.path.clone(),
        triple: g.triple.clone(),
        version: g.version.clone(),
    });

    HostToolchain {
        target: tc.target.triple.to_owned(),
        kiln_pin: crate::kiln_pin().to_owned(),
        clang_compat,
        llvm_dir,
        llvm_major,
        clangxx,
        libcxx_include_base,
        libcxx_include_dirs,
        gcc,
        libstdcxx_include_dirs,
        resource_dir: tc.resource_dir.clone(),
        search,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn host_toolchain_reflects_kiln_resource_dir_and_kiln_llvm_dir() {
        let tmp = ProbeDir::new("llvm22").unwrap();
        let fake_llvm = tmp.0.join("llvm-22");
        let target = Target::host();
        let per_target = fake_llvm.join("include").join(target.triple).join("c++/v1");
        std::fs::create_dir_all(fake_llvm.join("bin")).unwrap();
        std::fs::create_dir_all(fake_llvm.join("lib/clang/22")).unwrap();
        std::fs::create_dir_all(fake_llvm.join("include/c++/v1")).unwrap();
        std::fs::create_dir_all(&per_target).unwrap();
        for tool in ["opt", "llc", "clang++"] {
            let p = fake_llvm.join("bin").join(tool);
            OpenOptions::new().create_new(true).write(true).open(&p).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let custom_res = tmp.0.join("custom-resource");
        std::fs::create_dir_all(&custom_res).unwrap();

        let env = Environment::fixed([
            (OsString::from("KILN_LLVM_DIR"), fake_llvm.as_os_str().to_os_string()),
            (OsString::from("KILN_RESOURCE_DIR"), custom_res.as_os_str().to_os_string()),
        ]);

        let tc = Toolchain::new_in(Target::host(), None, None, None, &env);
        let info = from_kiln_toolchain(&tc, Vec::new());
        assert_eq!(info.kiln_pin, crate::kiln_pin());
        assert_eq!(info.clang_compat, DEFAULT_CLANG_COMPAT.major());
        assert_eq!(info.llvm_dir.as_deref(), Some(fake_llvm.to_str().unwrap()));
        assert_eq!(info.llvm_major, Some(22));
        assert_eq!(info.clangxx.as_deref(), Some(fake_llvm.join("bin/clang++").to_str().unwrap()));
        assert_eq!(
            info.libcxx_include_base.as_deref(),
            Some(fake_llvm.join("include/c++/v1").to_str().unwrap())
        );
        assert_eq!(
            info.libcxx_include_dirs,
            vec![
                per_target.to_str().unwrap().to_owned(),
                fake_llvm.join("include/c++/v1").to_str().unwrap().to_owned(),
            ]
        );
        assert_eq!(info.resource_dir, custom_res.to_str().unwrap());
    }

    #[test]
    fn host_toolchain_default_matches_kiln_driver() {
        let info = host_toolchain().expect("host_toolchain");
        assert!(!info.target.is_empty());
        assert_eq!(info.kiln_pin, crate::kiln_pin());
        assert_eq!(info.clang_compat, DEFAULT_CLANG_COMPAT.major());
        assert!(!info.resource_dir.is_empty());
        let direct = Toolchain::new(Target::host(), None, None, None);
        assert_eq!(info.llvm_dir, direct.llvm_dir().map(|p| p.to_string_lossy().into_owned()));
        assert_eq!(info.llvm_major, direct.llvm_dir().map(|_| direct.llvm_major()));
        assert_eq!(
            info.clangxx,
            direct.find_tool(Tool::Linker).map(|p| p.to_string_lossy().into_owned())
        );
        assert_eq!(info.resource_dir, direct.resource_dir);
        assert_eq!(info.gcc.as_ref().map(|g| &g.path), direct.gcc.as_ref().map(|g| &g.path));
        assert_eq!(info.search.len(), PROBE_FLAG_SETS.len());
        for (probe, expected_flags) in info.search.iter().zip(PROBE_FLAG_SETS) {
            let expected: Vec<String> = expected_flags.iter().map(|s| (*s).to_owned()).collect();
            assert_eq!(probe.flags, expected);
            assert!(probe.quote.is_empty(), "quote must be empty: {:?}", probe.quote);
            assert!(!probe.angled.is_empty(), "angled must be non-empty for {:?}", probe.flags);
        }
        // Confirm `-nobuiltininc` removes a non-empty builtin run (Design 257r §2).
        assert!(
            info.search[0].angled.len() > info.search[1].angled.len(),
            "default builtin run must be non-empty: with={:?} without={:?}",
            info.search[0].angled,
            info.search[1].angled
        );
        assert!(
            info.search[2].angled.len() > info.search[3].angled.len(),
            "libc++ builtin run must be non-empty: with={:?} without={:?}",
            info.search[2].angled,
            info.search[3].angled
        );
    }

    /// Design 257r §6 (kills M-KILN): `search` lists come from Kiln's actual
    /// parse entry (`parse_observer_with` -> `LookupLog`), NOT from a hand-built
    /// `SystemIncludes`. With `-isystem <dir>`, `<dir>` appears in `angled`;
    /// with `-nostdinc`, both `quote` and `angled` are empty.
    #[test]
    fn host_toolchain_search_lists_come_from_the_parse() {
        let tmp = ProbeDir::new("from-parse").unwrap();
        let extra = tmp.0.join("extra_isystem");
        std::fs::create_dir_all(&extra).unwrap();
        let empty = tmp.0.join("empty.cpp");
        OpenOptions::new().create_new(true).write(true).open(&empty).unwrap();

        let extra_str = extra.to_str().unwrap();
        let with_isys = probe_search_list(&["-isystem", extra_str], &tmp.0, &empty)
            .expect("probe with -isystem");
        assert!(
            with_isys
                .angled
                .iter()
                .any(|d| slip_spelling::real_path(Path::new(d)).ok().as_deref()
                    == Some(extra.as_path())),
            "-isystem directory must appear in lookup-log angled list: {:?}",
            with_isys.angled
        );

        let no_std = probe_search_list(&["-nostdinc"], &tmp.0, &empty).expect("probe -nostdinc");
        assert!(
            no_std.quote.is_empty() && no_std.angled.is_empty(),
            "-nostdinc must yield empty search lists: {no_std:?}"
        );
    }
}
