//! Exact physical sites to hand back to the ordinary planner in the M1 probe.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

#[derive(Debug, Default)]
pub struct UnforceSites(BTreeMap<Vec<u8>, BTreeSet<(u64, u64)>>);

impl UnforceSites {
    /// Load a tab-separated list of absolute input paths and pre-image ranges.
    ///
    /// # Errors
    /// Returns an error for an unreadable file or invalid range row.
    pub fn from_env() -> Result<Self, String> {
        let Some(path) = std::env::var_os("SLIP_CF_UNFORCE_SITES") else {
            return Ok(Self::default());
        };
        let path = Path::new(&path);
        let text = std::fs::read_to_string(path)
            .map_err(|err| format!("SLIP_CF_UNFORCE_SITES {}: {err}", path.display()))?;
        let mut out = Self::default();
        for (i, line) in text.lines().enumerate() {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut fields = line.split('\t');
            match (fields.next(), fields.next(), fields.next(), fields.next()) {
                (Some(path), Some(lo), Some(hi), None)
                    if Path::new(path).is_absolute()
                        && let (Ok(lo), Ok(hi)) = (lo.parse::<u64>(), hi.parse::<u64>())
                        && lo <= hi =>
                {
                    out.0.entry(path.as_bytes().to_vec()).or_default().insert((lo, hi));
                }
                _ => {
                    return Err(format!(
                        "SLIP_CF_UNFORCE_SITES {}: invalid absolute path or byte range on line {}",
                        path.display(),
                        i + 1
                    ));
                }
            }
        }
        Ok(out)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn contains(&self, path: &[u8], lo: u64, hi: u64) -> bool {
        self.0.get(path).is_some_and(|ranges| ranges.contains(&(lo, hi)))
    }
}
