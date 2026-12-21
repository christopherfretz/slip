//! Exact observer main paths are scoped to one invocation. No canonicalization,
//! case folding, suffix matching or file identity lookup is appropriate here.
use std::collections::BTreeSet;

use crate::args::{UnparsedArgs, os_bytes};
use crate::commands::{Failure, Result};

impl UnparsedArgs {
    pub(crate) fn resolve(&self, plan: &slip_model::Plan) -> Result<BTreeSet<Vec<u8>>> {
        let mut paths: BTreeSet<_> =
            self.paths.iter().map(|p| os_bytes(p.as_os_str()).into_owned()).collect();
        if let Some(file) = &self.file {
            let bytes = std::fs::read(file)
                .map_err(|err| Failure::Input(format!("cannot read {}: {err}", file.display())))?;
            for line in bytes.split(|&b| b == b'\n') {
                let path = line.strip_suffix(b"\r").unwrap_or(line);
                if !path.is_empty() {
                    paths.insert(path.to_vec());
                }
            }
        }
        if !paths.is_empty() {
            let mains: BTreeSet<_> =
                plan.observers.iter().map(|o| o.main.path.as_slice()).collect();
            if let Some(path) = paths.iter().find(|p| !mains.contains(p.as_slice())) {
                return Err(Failure::Usage(format!(
                    "`--allow-unparsed`: no plan observer has main path `{}`",
                    String::from_utf8_lossy(path)
                )));
            }
        }
        Ok(paths)
    }
}
