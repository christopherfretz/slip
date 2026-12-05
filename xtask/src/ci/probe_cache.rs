//! Fixture-only cache of raw Clang identity probe output.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Output;
use std::sync::{Mutex, PoisonError};
use std::time::SystemTime;

/// Raw identity probe results for the host's real driver. The fixture
/// supplies that driver before installing any stand-in or changing its PATH.
#[derive(Debug)]
pub struct ProbeCache {
    host_driver: PathBuf,
    probes: Mutex<BTreeMap<ProbeKey, Vec<Option<Output>>>>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct ProbeKey {
    real_path: PathBuf,
    device: u64,
    inode: u64,
    size: u64,
    modified: SystemTime,
    // A different spelling of the same file can select a different Clang
    // driver mode (for example clang-cl). Keep the invocation path as well.
    invocation: PathBuf,
    flags: Vec<Vec<String>>,
}

impl ProbeCache {
    pub fn new(host_driver: &Path) -> io::Result<Self> {
        Ok(Self { host_driver: host_driver.canonicalize()?, probes: Mutex::default() })
    }

    pub(super) fn key(&self, driver: &Path, flags: &[Vec<String>]) -> Option<ProbeKey> {
        let real_path = driver.canonicalize().ok()?;
        if real_path != self.host_driver {
            return None;
        }
        let file = fs::metadata(&real_path).ok()?;
        if !file.is_file() {
            return None;
        }
        Some(ProbeKey {
            real_path,
            device: file.dev(),
            inode: file.ino(),
            size: file.size(),
            modified: file.modified().ok()?,
            invocation: driver.to_owned(),
            flags: flags.to_vec(),
        })
    }

    pub(super) fn output(
        &self,
        key: &ProbeKey,
        probe: usize,
        run: impl FnOnce() -> io::Result<Output>,
    ) -> io::Result<Output> {
        let mut cache = self.probes.lock().unwrap_or_else(PoisonError::into_inner);
        if self.key(&key.invocation, &key.flags).as_ref() != Some(key) {
            drop(cache);
            return run();
        }
        let outcomes = cache.entry(key.clone()).or_insert_with(|| vec![None; key.flags.len()]);
        if let Some(out) = &outcomes[probe] {
            return Ok(out.clone());
        }
        let out = run()?;
        // A file replaced during a probe does not populate the old key.
        if self.key(&key.invocation, &key.flags).as_ref() == Some(key) {
            outcomes[probe] = Some(out.clone());
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::process::ExitStatusExt as _;
    use std::process::ExitStatus;
    use std::sync::atomic::Ordering;
    use std::time::Duration;

    fn copy_of_clang() -> (super::super::PreflightScratchGuard, PathBuf) {
        let path = std::env::var_os("PATH");
        let driver = crate::corpus::find_tool("clang++-19", path.as_deref()).unwrap();
        let seq = super::super::PREFLIGHT_ORACLE_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("wp283-probe-cache-{}-{seq}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let guard = super::super::PreflightScratchGuard(dir.clone());
        let file = dir.join("clang++");
        fs::copy(driver, &file).unwrap();
        (guard, file)
    }

    fn raw_output() -> Output {
        Output {
            status: ExitStatus::from_raw(3 << 8),
            stdout: b"out\x00\xff".to_vec(),
            stderr: b"err\r\n\xfe".to_vec(),
        }
    }

    #[test]
    fn wp283_probe_cache_mtime_change_misses() {
        let (_scratch, driver) = copy_of_clang();
        let cache = ProbeCache::new(&driver).unwrap();
        let flags = [Vec::new()];
        let key = cache.key(&driver, &flags).unwrap();
        cache.output(&key, 0, || Ok(raw_output())).unwrap();
        let original = fs::metadata(&driver).unwrap();
        fs::File::open(&driver)
            .unwrap()
            .set_modified(original.modified().unwrap() + Duration::from_secs(2))
            .unwrap();
        let changed = fs::metadata(&driver).unwrap();
        assert_ne!(original.modified().unwrap(), changed.modified().unwrap());
        assert_eq!((original.ino(), original.size()), (changed.ino(), changed.size()));
        let stale = cache
            .output(&key, 0, || {
                Ok(Output { stderr: b"stale batch bypassed".to_vec(), ..raw_output() })
            })
            .unwrap();
        assert_eq!(stale.stderr, b"stale batch bypassed");

        let key = cache.key(&driver, &flags).unwrap();
        let out = cache
            .output(&key, 0, || Ok(Output { stderr: b"fresh".to_vec(), ..raw_output() }))
            .unwrap();
        assert_eq!(out.stderr, b"fresh");
    }

    #[test]
    fn wp283_probe_cache_preserves_raw_bytes_and_exact_flags() {
        let (_scratch, driver) = copy_of_clang();
        let cache = ProbeCache::new(&driver).unwrap();
        let no_builtin = "-nobuiltininc".to_owned();
        let libcxx = "-stdlib=libc++".to_owned();
        let flags = [vec![], vec![no_builtin.clone(), libcxx.clone()]];
        let key = cache.key(&driver, &flags).unwrap();
        let out = cache.output(&key, 0, || Ok(raw_output())).unwrap();
        assert_eq!(out, raw_output());
        let hit = cache.output(&key, 0, || panic!("same probe must hit")).unwrap();
        assert_eq!(hit, out);

        let key = cache.key(&driver, &[vec![], vec![libcxx, no_builtin]]).unwrap();
        let out = cache
            .output(&key, 0, || Ok(Output { stdout: b"reordered".to_vec(), ..raw_output() }))
            .unwrap();
        assert_eq!(out.stdout, b"reordered");

        let alias = driver.with_file_name("clang-cl");
        std::os::unix::fs::symlink(&driver, &alias).unwrap();
        let key = cache.key(&alias, &flags).unwrap();
        let out = cache
            .output(&key, 0, || {
                Ok(Output { stdout: b"another invocation".to_vec(), ..raw_output() })
            })
            .unwrap();
        assert_eq!(out.stdout, b"another invocation");
    }
}
