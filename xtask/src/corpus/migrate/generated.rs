//! Measurement only. Exact file overrides of the rebuilt build tree, checked
//! against every selected translation unit's first map before using the result.
use super::{Layout, Record, obj, write_file_atomic};
use slip_exec::store::{Access, Object, Store};
use slip_model::{
    Digest, Observer, Phase, Shard, Status,
    hash::content_digest,
    json::{self, Value},
    overlay::Overlay,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::{OsStr, OsString},
    fs,
    os::unix::ffi::OsStrExt,
    path::{Component, Path, PathBuf},
};

pub(super) struct Experiment {
    pub manifest: OsString,
    headers: BTreeMap<String, Digest>,
    outside: Option<Value>,
    // Probe only: generated headers of a dependency that stays are read, not owned.
    readonly: Vec<PathBuf>,
}

fn header(p: &Path) -> bool {
    (p.starts_with("build/include") || p.starts_with("build/lib"))
        && p.components().all(|c| matches!(c, Component::Normal(_)))
        && matches!(
            p.extension().and_then(OsStr::to_str),
            Some("h" | "H" | "hh" | "hpp" | "hxx" | "h++" | "inc" | "def" | "inl")
        )
}

fn read_manifest(
    root: &Path,
    text: &str,
    readonly: &[PathBuf],
) -> Result<BTreeMap<String, Digest>, String> {
    let mut headers = BTreeMap::new();
    for line in text.lines() {
        let rel = Path::new(line);
        let full = root.join(rel);
        if !header(rel)
            || line.contains(['\t', '\r'])
            || !full.canonicalize().is_ok_and(|p| p.as_os_str() == full.as_os_str())
            || !full.is_file()
            || readonly.iter().any(|p| full.starts_with(p))
        {
            return Err(format!("not a canonical generated header: {line}"));
        }
        let data = fs::read(&full).map_err(|e| format!("{line}: {e}"))?;
        if headers.insert(line.to_owned(), content_digest(&data)).is_some() {
            return Err(format!("duplicate generated header: {line}"));
        }
    }
    if headers.is_empty() {
        return Err("empty generated input list".into());
    }
    Ok(headers)
}

pub(super) fn load(
    record: &Record,
    corpus: &str,
    layout: &Layout,
    owned: &mut Vec<PathBuf>,
    readonly: &[PathBuf],
) -> Result<Option<Experiment>, String> {
    let Some(manifest) = std::env::var_os("SLIP_GENERATED_INPUTS") else { return Ok(None) };
    // Probe only: any LLVM target takes an inventory, so the migration shapes built on the
    // support closure can be measured with their generated headers owned.
    if !matches!(record, Record::Target(_))
        || corpus != "llvm"
        || !Path::new(&manifest).is_absolute()
    {
        return Err("SLIP_GENERATED_INPUTS needs an absolute inventory and an LLVM target".into());
    }
    let text = fs::read_to_string(&manifest).map_err(|e| format!("generated inventory: {e}"))?;
    let headers = read_manifest(&layout.dir, &text, readonly)?;
    let outside = std::env::var_os("SLIP_GENERATED_OUTSIDE")
        .map(|path| {
            let data = fs::read(path).map_err(|e| format!("outside coverage: {e}"))?;
            let doc = json::parse(&data).map_err(|e| e.to_string())?;
            if doc.get("database").and_then(Value::as_str) != layout.database().to_str() {
                return Err("outside reader database mismatch".to_string());
            }
            let mut paths = BTreeSet::new();
            for row in doc.get("shared").and_then(Value::as_array).ok_or("missing shared list")? {
                paths.insert(row.get("path").and_then(Value::as_str).ok_or("missing shared path")?);
            }
            for row in doc
                .get("no_outside_evidence")
                .and_then(Value::as_array)
                .ok_or("missing outside evidence list")?
            {
                paths.insert(row.as_str().ok_or("bad outside coverage path")?);
            }
            if !paths.into_iter().eq(headers.keys().map(String::as_str)) {
                return Err("outside audit and generated inventory differ".into());
            }
            Ok(doc)
        })
        .transpose()?;
    owned.extend(headers.keys().map(|name| layout.dir.join(name)));
    Ok(Some(Experiment { manifest, headers, outside, readonly: readonly.to_vec() }))
}

impl Experiment {
    pub(super) fn verify<'a>(
        &self,
        layout: &Layout,
        work: &Path,
        store_dir: &Path,
        plan: Digest,
        observers: impl Iterator<Item = &'a Observer>,
        overlay: Option<&str>,
    ) -> Result<Value, String> {
        let store = Store::open(store_dir, Access::Shared).map_err(|e| e.to_string())?;
        let mut inputs = BTreeMap::new();
        for o in observers {
            let bytes = store
                .read_shard(&plan, Phase::Map, 1, &o.id)
                .map_err(|e| e.to_string())?
                .ok_or_else(|| format!("missing map.1 for {}", o.id))?;
            let shard = Shard::from_bytes(&bytes).map_err(|e| e.to_string())?;
            if shard.phase != Phase::Map
                || shard.round != 1
                || shard.observer != o.id
                || shard.outcome.status != Status::Ok
            {
                return Err(format!("failed or mismatched map.1 for {}", o.id));
            }
            for input in shard.inputs.ok_or("map.1 lacks inputs")? {
                let path = Path::new(OsStr::from_bytes(&input.path));
                let Ok(rel) = path.strip_prefix(&layout.dir) else { continue };
                if header(rel) {
                    if self.readonly.iter().any(|p| path.starts_with(p)) {
                        continue;
                    }
                    let name = rel.to_str().ok_or("generated path is not UTF8")?;
                    if self.headers.get(name) != Some(&input.content) {
                        return Err(format!("unexpected or stale generated input {name}"));
                    }
                    inputs.insert(name.to_owned(), input.content);
                }
            }
        }
        if inputs != self.headers {
            return Err("not all generated headers were read by this closure".into());
        }
        let pre = Value::Array(
            inputs
                .into_iter()
                .map(|(name, digest)| {
                    obj(vec![("path", Value::Str(name)), ("pre", Value::Str(digest.to_string()))])
                })
                .collect(),
        );
        write_file_atomic(
            &work.join("generated-inputs.json"),
            json::write_compact(&pre).map_err(|e| e.to_string())?.as_bytes(),
        )?;
        let mut changed = BTreeSet::new();
        if let Some(hex) = overlay {
            let id = Digest::from_hex(hex).ok_or("bad generated overlay id")?;
            let bytes = store
                .read_object(Object::Overlay, &id)
                .map_err(|e| e.to_string())?
                .ok_or("missing generated overlay")?;
            let (image, actual) = Overlay::from_bytes_with_id(&bytes).map_err(|e| e.to_string())?;
            if actual != id {
                return Err("generated overlay id mismatch".into());
            }
            for file in &image.files {
                let path = Path::new(OsStr::from_bytes(&file.path));
                if path.starts_with(&layout.build) {
                    let name = path
                        .strip_prefix(&layout.dir)
                        .unwrap()
                        .to_str()
                        .ok_or("non-UTF8 generated path")?;
                    if self.headers.get(name) != Some(&file.pre.content) {
                        return Err(format!("unexpected generated write: {name}"));
                    }
                    if file.pre.content != file.post.content {
                        changed.insert(name.to_owned());
                    }
                }
            }
            write_file_atomic(&work.join("generated.ovly"), &bytes)?;
        }
        let exposure = if let Some(audit) = &self.outside {
            let mut shared = Vec::new();
            for row in audit.get("shared").and_then(Value::as_array).ok_or("missing shared")? {
                let name = row.get("path").and_then(Value::as_str).ok_or("missing shared name")?;
                shared.push(obj(vec![
                    ("path", Value::Str(name.to_owned())),
                    ("rewritten", Value::Bool(changed.contains(name))),
                    ("outside_mains", row.get("outside_mains").cloned().unwrap_or(Value::Null)),
                ]));
            }
            obj(vec![
                (
                    "coverage_complete",
                    audit.get("coverage_complete").cloned().unwrap_or(Value::Bool(false)),
                ),
                ("counts", audit.get("counts").cloned().unwrap_or(Value::Null)),
                ("shared", Value::Array(shared)),
            ])
        } else {
            obj(vec![
                ("coverage_complete", Value::Bool(false)),
                ("reason", Value::Str("not measured".into())),
            ])
        };
        Ok(obj(vec![
            ("inputs", pre),
            ("rewritten", Value::Array(changed.into_iter().map(Value::Str).collect())),
            ("outside", exposure),
        ]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn generated_exact_files_only() {
        let dir = std::env::temp_dir().join(format!("generated-owned-{}", std::process::id()));
        fs::create_dir_all(dir.join("build/include")).unwrap();
        fs::create_dir_all(dir.join("build/lib/IR")).unwrap();
        let root = dir.canonicalize().unwrap();
        let a = "build/include/A.h";
        let b = "build/lib/IR/t.inc";
        fs::write(root.join(a), b"one").unwrap();
        fs::write(root.join(b), b"two").unwrap();
        std::os::unix::fs::symlink(root.join(b), root.join("build/include/S.h")).unwrap();
        let got = read_manifest(&root, &format!("{a}\n{b}\n"), &[]).unwrap();
        assert_eq!(got.len(), 2);
        assert_eq!(got[b], content_digest(b"two"));
        for bad in [
            "",
            "build/include",
            "build/include/S.h",
            "build/include/../include/A.h",
            "src/A.h",
            "build/include/A.h\nbuild/include/A.h",
            "build/lib/IR/a.cpp",
            "/usr/include/stdio.h",
        ] {
            assert!(read_manifest(&root, bad, &[]).is_err(), "{bad}");
        }
        assert!(read_manifest(&root, a, &[root.join("build/include")]).is_err());
        fs::remove_dir_all(dir).unwrap();
    }
}
