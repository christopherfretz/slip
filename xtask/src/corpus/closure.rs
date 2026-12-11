//! The link closure of a `CMake` target, from `CMake`'s file API
//! (codemodel-v2): the targets it links, transitively, and every source they
//! compile (`spec/harness.md` §6.6). `corpus support-tests` (WP-364) and the
//! breadth registry's closure targets (`corpus target run`) both read it.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Component, Path, PathBuf};

use slip_model::json::{self, Value};

/// One target of the codemodel.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TargetInfo {
    pub name: String,
    /// The ids of the targets it depends on (link and build order).
    pub dependencies: Vec<String>,
    /// The sources it compiles, as the codemodel spells them (relative to
    /// the top source directory, or absolute).
    pub compiled: Vec<String>,
    /// Its artifacts, relative to the build directory.
    pub artifacts: Vec<String>,
}

/// Reads one target object of the codemodel (`target-*.json`).
pub fn parse_target(doc: &Value) -> Result<TargetInfo, String> {
    let name = doc.get("name").and_then(Value::as_str).ok_or("codemodel target has no name")?;
    let ids = |key: &str, field: &str| -> Vec<String> {
        doc.get(key)
            .and_then(Value::as_array)
            .unwrap_or_default()
            .iter()
            .filter_map(|d| d.get(field).and_then(Value::as_str).map(str::to_owned))
            .collect()
    };
    let compiled = doc
        .get("sources")
        .and_then(Value::as_array)
        .unwrap_or_default()
        .iter()
        .filter(|s| s.get("compileGroupIndex").is_some())
        .filter_map(|s| s.get("path").and_then(Value::as_str).map(str::to_owned))
        .collect();
    Ok(TargetInfo {
        name: name.to_owned(),
        dependencies: ids("dependencies", "id"),
        compiled,
        artifacts: ids("artifacts", "path"),
    })
}

/// The link closure of the target named `root`: every target it depends
/// on, transitively, by id, with itself.
pub fn closure<'a>(
    targets: &'a BTreeMap<String, TargetInfo>,
    root: &str,
) -> Result<Vec<&'a TargetInfo>, String> {
    let start = targets
        .iter()
        .find(|(_, t)| t.name == root)
        .map(|(id, _)| id.clone())
        .ok_or_else(|| format!("the build has no target `{root}`"))?;
    let mut seen = BTreeSet::new();
    let mut stack = vec![start];
    while let Some(id) = stack.pop() {
        if !seen.insert(id.clone()) {
            continue;
        }
        let t = targets.get(&id).ok_or_else(|| format!("codemodel: unknown target id `{id}`"))?;
        stack.extend(t.dependencies.iter().cloned());
    }
    Ok(seen.iter().map(|id| &targets[id]).collect())
}

/// `path` (as the codemodel spells it, relative to `source_dir` or
/// absolute) relative to `root`, with `/` separators; `Err` if it lies
/// outside `root` or is not plain.
pub fn root_relative(path: &str, source_dir: &Path, root: &Path) -> Result<String, String> {
    let full = source_dir.join(path);
    let mut parts: Vec<&std::ffi::OsStr> = Vec::new();
    for c in full.components() {
        match c {
            Component::RootDir => parts.clear(),
            Component::Normal(p) => parts.push(p),
            Component::CurDir => {}
            Component::ParentDir => {
                parts.pop();
            }
            Component::Prefix(_) => return Err(format!("{path}: not a Unix path")),
        }
    }
    let plain: PathBuf = std::iter::once(Component::RootDir.as_os_str()).chain(parts).collect();
    let rel = plain
        .strip_prefix(root)
        .map_err(|_| format!("{} is outside {}", plain.display(), root.display()))?;
    rel.to_str().map(str::to_owned).ok_or_else(|| format!("{}: not UTF-8", rel.display()))
}

/// What the file API says about one build tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Closure {
    /// The targets of the closure, sorted.
    pub targets: Vec<String>,
    /// Every source they compile, relative to the source root.
    pub units: BTreeSet<String>,
    /// The root target's binary.
    pub binary: PathBuf,
}

/// The file API query a configure needs, relative to the build directory.
pub const FILE_API_QUERY: &str = ".cmake/api/v1/query/codemodel-v2";
const FILE_API_REPLY: &str = ".cmake/api/v1/reply";

/// Writes the (empty) codemodel-v2 query into `build`, so the next
/// configure answers it.
pub fn write_query(build: &Path) -> Result<(), String> {
    let query = build.join(FILE_API_QUERY);
    if let Some(dir) = query.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    }
    fs::write(&query, b"").map_err(|e| format!("cannot write {}: {e}", query.display()))
}

pub fn read_json(path: &Path) -> Result<Value, String> {
    let bytes = fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    json::parse(&bytes).map_err(|e| format!("{}: invalid JSON: {e}", path.display()))
}

/// Reads every target of the codemodel from the file API reply in `build`,
/// by id.
pub fn read_codemodel(build: &Path) -> Result<BTreeMap<String, TargetInfo>, String> {
    let reply = build.join(FILE_API_REPLY);
    let mut index = None;
    for entry in
        fs::read_dir(&reply).map_err(|e| format!("cannot read {}: {e}", reply.display()))?
    {
        let name = entry.map_err(|e| format!("{}: {e}", reply.display()))?.file_name();
        let name = name.to_string_lossy().into_owned();
        if name.starts_with("index-")
            && Path::new(&name).extension().is_some_and(|e| e.eq_ignore_ascii_case("json"))
        {
            index = index.max(Some(name));
        }
    }
    let index = index.ok_or_else(|| format!("{} has no index file", reply.display()))?;
    let index = read_json(&reply.join(index))?;
    let codemodel = index
        .get("reply")
        .and_then(|r| r.get("codemodel-v2"))
        .and_then(|c| c.get("jsonFile"))
        .and_then(Value::as_str)
        .ok_or("file API index has no codemodel-v2 reply")?;
    let codemodel = read_json(&reply.join(codemodel))?;
    let listed = codemodel
        .get("configurations")
        .and_then(Value::as_array)
        .and_then(<[Value]>::first)
        .and_then(|c| c.get("targets"))
        .and_then(Value::as_array)
        .ok_or("codemodel has no configuration with targets")?;
    let mut targets = BTreeMap::new();
    for t in listed {
        let (Some(id), Some(file)) =
            (t.get("id").and_then(Value::as_str), t.get("jsonFile").and_then(Value::as_str))
        else {
            return Err("codemodel target without id or jsonFile".to_owned());
        };
        targets.insert(id.to_owned(), parse_target(&read_json(&reply.join(file))?)?);
    }
    Ok(targets)
}

/// Reads the closure of the target named `target` from the file API reply
/// in `build`.
pub fn read_closure(
    build: &Path,
    source_dir: &Path,
    root: &Path,
    target: &str,
) -> Result<Closure, String> {
    let targets = read_codemodel(build)?;
    closure_of(&targets, build, source_dir, root, target)
}

/// The [`Closure`] of `target` in `targets`, a codemodel of `build`.
pub fn closure_of(
    targets: &BTreeMap<String, TargetInfo>,
    build: &Path,
    source_dir: &Path,
    root: &Path,
    target: &str,
) -> Result<Closure, String> {
    let members = closure(targets, target)?;
    let mut units = BTreeSet::new();
    for t in &members {
        for s in &t.compiled {
            units.insert(root_relative(s, source_dir, root)?);
        }
    }
    let binary = members
        .iter()
        .find(|t| t.name == target)
        .and_then(|t| t.artifacts.first())
        .map(|a| build.join(a))
        .ok_or_else(|| format!("codemodel: `{target}` has no artifact"))?;
    let mut names: Vec<String> = members.iter().map(|t| t.name.clone()).collect();
    names.sort();
    Ok(Closure { targets: names, units, binary })
}

#[cfg(test)]
mod tests {
    use super::*;

    const TARGET: &str = "SupportTests";

    fn obj(entries: Vec<(&str, Value)>) -> Value {
        Value::Object(entries.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
    }

    fn u64_val(v: u64) -> Value {
        Value::Int(i128::from(v))
    }

    #[test]
    fn wp364_closure_follows_dependencies() {
        let target = |name: &str, deps: &[&str], srcs: &[&str]| {
            let doc = obj(vec![
                ("name", Value::Str(name.to_owned())),
                (
                    "dependencies",
                    Value::Array(
                        deps.iter()
                            .map(|d| obj(vec![("id", Value::Str((*d).to_owned()))]))
                            .collect(),
                    ),
                ),
                (
                    "sources",
                    Value::Array(
                        srcs.iter()
                            .map(|s| {
                                let mut e = vec![("path", Value::Str((*s).to_owned()))];
                                if Path::new(s).extension().is_none_or(|e| e != "h") {
                                    e.push(("compileGroupIndex", u64_val(0)));
                                }
                                obj(e)
                            })
                            .collect(),
                    ),
                ),
            ]);
            parse_target(&doc).unwrap()
        };
        let targets: BTreeMap<String, TargetInfo> = [
            (
                "t#",
                target(
                    TARGET,
                    &["s#", "g#"],
                    &["unittests/Support/A.cpp", "unittests/Support/A.h"],
                ),
            ),
            ("s#", target("LLVMSupport", &["d#", "tg#"], &["lib/Support/B.cpp"])),
            ("d#", target("LLVMDemangle", &[], &["lib/Demangle/C.cpp"])),
            ("tg#", target("tablegen", &["s#"], &[])),
            ("g#", target("llvm_gtest", &[], &["/r/third-party/unittest/gtest-all.cc"])),
            ("x#", target("Unrelated", &[], &["lib/IR/D.cpp"])),
        ]
        .into_iter()
        .map(|(id, t)| (id.to_owned(), t))
        .collect();
        let mut names: Vec<&str> =
            closure(&targets, TARGET).unwrap().iter().map(|t| t.name.as_str()).collect();
        names.sort_unstable();
        assert_eq!(names, ["LLVMDemangle", "LLVMSupport", TARGET, "llvm_gtest", "tablegen"]);
        assert_eq!(targets["t#"].compiled, ["unittests/Support/A.cpp"]);
        assert!(closure(&targets, "Missing").is_err());
    }

    #[test]
    fn wp364_root_relative() {
        let (src, root) = (Path::new("/r/llvm"), Path::new("/r"));
        assert_eq!(
            root_relative("lib/Support/A.cpp", src, root).unwrap(),
            "llvm/lib/Support/A.cpp"
        );
        assert_eq!(
            root_relative("/r/third-party/unittest/x.cc", src, root).unwrap(),
            "third-party/unittest/x.cc"
        );
        assert_eq!(root_relative("../cmake/y.c", src, root).unwrap(), "cmake/y.c");
        assert!(root_relative("/elsewhere/z.c", src, root).is_err());
    }
}
