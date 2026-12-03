//! Host toolchain selection reported by Kiln (`kiln_driver::toolchain::Toolchain`).
//!
//! Exposes Kiln's own host toolchain resolution without leaking any Kiln types
//! across the `slip_kiln` boundary (`spec/harness.md` §3 `kiln-boundary`,
//! `docs/wp/WP-257.md`).

use std::path::Path;

use kiln_driver::env::Environment;
use kiln_driver::toolchain::{StdLib, SystemIncludes, Target, Toolchain};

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

/// The host toolchain Kiln selected for C++ parsing (`kiln_driver::toolchain::Toolchain`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostToolchain {
    /// Normalized host target triple (e.g. `aarch64-unknown-linux-gnu`).
    pub target: String,
    /// Selected LLVM installation prefix (`Toolchain::llvm_dir()`), if found.
    pub llvm_dir: Option<String>,
    /// Selected LLVM installation's major version (`Toolchain::llvm_major()`),
    /// present only when `llvm_dir` is `Some`.
    pub llvm_major: Option<u32>,
    /// Selected libc++ include directory from `Toolchain::system_include_specs`
    /// with `StdLib::LibCxx` (canonicalized when present on disk), or `None`
    /// when Kiln found no libc++ headers.
    pub libcxx_include_base: Option<String>,
    /// Selected GCC installation (`Toolchain::gcc`), if found.
    pub gcc: Option<GccInstallInfo>,
    /// Selected libstdc++ include directories from `Toolchain::system_include_specs`
    /// with `StdLib::LibStdCxx` (canonicalized when present on disk).
    pub libstdcxx_include_dirs: Vec<String>,
    /// Selected resource directory (`Toolchain::resource_dir`).
    pub resource_dir: String,
}

/// Resolves Kiln's host toolchain in the current process environment.
pub fn host_toolchain() -> HostToolchain {
    host_toolchain_in(&Environment::process())
}

/// Resolves Kiln's host toolchain in `env` (`PATH`, `KILN_LLVM_DIR`,
/// `KILN_RESOURCE_DIR`).
fn host_toolchain_in(env: &Environment) -> HostToolchain {
    let tc = Toolchain::new_in(Target::host(), None, None, None, env);
    from_kiln_toolchain(&tc)
}

fn normalize_dir(path: &str) -> String {
    slip_spelling::real_path(Path::new(path))
        .map_or_else(|_| path.to_owned(), |p| p.to_string_lossy().into_owned())
}

fn from_kiln_toolchain(tc: &Toolchain) -> HostToolchain {
    let llvm_dir = tc.llvm_dir().map(|p| p.to_string_lossy().into_owned());
    let llvm_major = llvm_dir.as_ref().map(|_| tc.llvm_major());

    let clang_major = tc.llvm_major();
    let base_opts = SystemIncludes {
        nostdinc: false,
        nostdincxx: true,
        nostdlibinc: false,
        nobuiltininc: false,
        stdlib: StdLib::LibStdCxx,
        clang_major,
    };
    let non_cxx_count = tc.system_include_specs(&base_opts, true).len();

    let libcxx_all = tc.system_include_specs(
        &SystemIncludes { nostdincxx: false, stdlib: StdLib::LibCxx, ..base_opts },
        true,
    );
    let libcxx_count = libcxx_all.len().saturating_sub(non_cxx_count);
    // `Toolchain::libcxx_dirs` pushes optional `<base>/<triple>/c++/v1` first
    // and `<base>/c++/v1` last; the last entry is the libc++ include base.
    let libcxx_include_base =
        libcxx_all.into_iter().take(libcxx_count).next_back().map(|d| normalize_dir(&d.path));

    let libstdcxx_all = tc.system_include_specs(
        &SystemIncludes { nostdincxx: false, stdlib: StdLib::LibStdCxx, ..base_opts },
        true,
    );
    let libstdcxx_count = libstdcxx_all.len().saturating_sub(non_cxx_count);
    let libstdcxx_include_dirs: Vec<String> =
        libstdcxx_all.into_iter().take(libstdcxx_count).map(|d| normalize_dir(&d.path)).collect();

    let gcc = tc.gcc.as_ref().map(|g| GccInstallInfo {
        path: g.path.clone(),
        triple: g.triple.clone(),
        version: g.version.clone(),
    });

    HostToolchain {
        target: tc.target.triple.to_owned(),
        llvm_dir,
        llvm_major,
        libcxx_include_base,
        gcc,
        libstdcxx_include_dirs,
        resource_dir: tc.resource_dir.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let n = NEXT.fetch_add(1, Ordering::Relaxed);
            let base = std::env::var_os("SLIP_TEST_ROOT")
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
                .or_else(|| option_env!("CARGO_TARGET_DIR").map(PathBuf::from))
                .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target"));
            let dir = base.join(format!("slip-kiln-tc-{}-{n}-{tag}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let dir = slip_spelling::real_path(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn host_toolchain_reflects_kiln_resource_dir_and_kiln_llvm_dir() {
        let tmp = TempDir::new("llvm22");
        let fake_llvm = tmp.0.join("llvm-22");
        std::fs::create_dir_all(fake_llvm.join("bin")).unwrap();
        std::fs::create_dir_all(fake_llvm.join("lib/clang/22")).unwrap();
        std::fs::create_dir_all(fake_llvm.join("include/c++/v1")).unwrap();
        for tool in ["opt", "llc", "clang++"] {
            let p = fake_llvm.join("bin").join(tool);
            std::fs::write(&p, "").unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let custom_res = tmp.0.join("custom-resource");
        std::fs::create_dir_all(&custom_res).unwrap();

        let env = Environment::fixed([
            (OsString::from("KILN_LLVM_DIR"), fake_llvm.as_os_str().to_os_string()),
            (OsString::from("KILN_RESOURCE_DIR"), custom_res.as_os_str().to_os_string()),
        ]);

        let info = host_toolchain_in(&env);
        assert_eq!(info.llvm_dir.as_deref(), Some(fake_llvm.to_str().unwrap()));
        assert_eq!(info.llvm_major, Some(22));
        assert_eq!(
            info.libcxx_include_base.as_deref(),
            Some(fake_llvm.join("include/c++/v1").to_str().unwrap())
        );
        assert_eq!(info.resource_dir, custom_res.to_str().unwrap());
    }

    #[test]
    fn host_toolchain_default_matches_kiln_driver() {
        let info = host_toolchain();
        assert!(!info.target.is_empty());
        assert!(!info.resource_dir.is_empty());
        let direct = Toolchain::new(Target::host(), None, None, None);
        assert_eq!(info.llvm_dir, direct.llvm_dir().map(|p| p.to_string_lossy().into_owned()));
        assert_eq!(info.llvm_major, direct.llvm_dir().map(|_| direct.llvm_major()));
        assert_eq!(info.resource_dir, direct.resource_dir);
        assert_eq!(info.gcc.as_ref().map(|g| &g.path), direct.gcc.as_ref().map(|g| &g.path));
    }
}
