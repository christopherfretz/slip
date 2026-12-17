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
    /// The `CMake` target type (`"EXECUTABLE"`, `"STATIC_LIBRARY"`, `"UTILITY"`, …).
    pub target_type: String,
    /// The ids of the targets it depends on (link and build order).
    pub dependencies: Vec<String>,
    /// The sources it compiles, as the codemodel spells them (relative to
    /// the top source directory, or absolute).
    pub compiled: Vec<String>,
    /// Its artifacts, relative to the build directory.
    pub artifacts: Vec<String>,
    /// External library flags from `link.commandFragments` (`role == "libraries"`):
    /// `-l…`, `-pthread`, `-L…`, and absolute shared library paths.
    pub link_libraries: Vec<String>,
}

fn is_external_link_lib(tok: &str) -> bool {
    if tok.starts_with("-l") || tok.starts_with("-L") || tok == "-pthread" {
        return true;
    }
    if tok.starts_with('/') {
        let ext_ok = Path::new(tok)
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("so") || e.eq_ignore_ascii_case("dylib"));
        return ext_ok || tok.to_ascii_lowercase().contains(".so.");
    }
    false
}

/// Reads one target object of the codemodel (`target-*.json`).
pub fn parse_target(doc: &Value) -> Result<TargetInfo, String> {
    let name = doc.get("name").and_then(Value::as_str).ok_or("codemodel target has no name")?;
    let target_type = doc.get("type").and_then(Value::as_str).unwrap_or_default().to_owned();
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
    let mut link_libraries = Vec::new();
    if let Some(frags) =
        doc.get("link").and_then(|l| l.get("commandFragments")).and_then(Value::as_array)
    {
        for f in frags {
            if f.get("role").and_then(Value::as_str) != Some("libraries") {
                continue;
            }
            if let Some(text) = f.get("fragment").and_then(Value::as_str) {
                for tok in text.split_whitespace() {
                    if is_external_link_lib(tok) && !link_libraries.iter().any(|x| x == tok) {
                        link_libraries.push(tok.to_owned());
                    }
                }
            }
        }
    }
    Ok(TargetInfo {
        name: name.to_owned(),
        target_type,
        dependencies: ids("dependencies", "id"),
        compiled,
        artifacts: ids("artifacts", "path"),
        link_libraries,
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

/// The link closure of one `CMake` target without requiring an executable
/// artifact (used for extra `closure_targets` libraries as well as test
/// binaries).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetClosure {
    /// The targets of the closure, sorted.
    pub targets: Vec<String>,
    /// Every source they compile, relative to the source root.
    pub units: BTreeSet<String>,
}

/// The link closure of `target` in `targets`: every transitive dependency
/// target name (sorted) and every compiled source unit (relative to `root`).
pub fn target_closure(
    targets: &BTreeMap<String, TargetInfo>,
    source_dir: &Path,
    root: &Path,
    target: &str,
) -> Result<TargetClosure, String> {
    let members = closure(targets, target)?;
    let mut units = BTreeSet::new();
    for t in &members {
        for s in &t.compiled {
            units.insert(root_relative(s, source_dir, root)?);
        }
    }
    let mut names: Vec<String> = members.iter().map(|t| t.name.clone()).collect();
    names.sort();
    Ok(TargetClosure { targets: names, units })
}

/// The [`Closure`] of `target` in `targets`, a codemodel of `build`.
pub fn closure_of(
    targets: &BTreeMap<String, TargetInfo>,
    build: &Path,
    source_dir: &Path,
    root: &Path,
    target: &str,
) -> Result<Closure, String> {
    let cl = target_closure(targets, source_dir, root, target)?;
    let binary = targets
        .values()
        .find(|t| t.name == target)
        .and_then(|t| t.artifacts.first())
        .map(|a| build.join(a))
        .ok_or_else(|| format!("codemodel: `{target}` has no artifact"))?;
    Ok(Closure { targets: cl.targets, units: cl.units, binary })
}

/// What is needed to link a `STATIC_LIBRARY` target `--whole-archive` with
/// its closure into a shared object with `-Wl,--no-undefined`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaticLinkSpec {
    pub target: String,
    /// The target's own static archive, relative to the build directory.
    pub archive: String,
    /// Static archives of other `STATIC_LIBRARY` targets in the target's
    /// transitive closure, relative to the build directory, sorted.
    pub dep_archives: Vec<String>,
    /// External library flags (`-l…`, `-pthread`, `-L…`, absolute `.so` paths),
    /// deduplicated in stable order.
    pub external_libs: Vec<String>,
}

/// Builds a [`StaticLinkSpec`] for `target` when it is a `STATIC_LIBRARY` in
/// `targets`, or `Ok(None)` for any other target type (e.g. an executable or
/// shared library, which `make` already links). `sibling_targets` names other
/// targets in the same run (such as the target's test binaries) whose
/// `link.commandFragments` carry external system libraries for shared
/// dependencies.
pub fn static_link_spec(
    targets: &BTreeMap<String, TargetInfo>,
    target: &str,
    sibling_targets: &[String],
) -> Result<Option<StaticLinkSpec>, String> {
    let Some((root_id, root)) = targets.iter().find(|(_, t)| t.name == target) else {
        return Err(format!("the build has no target `{target}`"));
    };
    if root.target_type != "STATIC_LIBRARY" {
        return Ok(None);
    }
    let archive = root
        .artifacts
        .first()
        .cloned()
        .ok_or_else(|| format!("codemodel: static library `{target}` has no artifact"))?;
    let members = closure(targets, target)?;
    let mut dep_archives = BTreeSet::new();
    let mut external_libs = Vec::new();
    let mut push_libs = |libs: &[String]| {
        for lib in libs {
            if !external_libs.iter().any(|x| x == lib) {
                external_libs.push(lib.clone());
            }
        }
    };
    for m in &members {
        if m.name != target && m.target_type == "STATIC_LIBRARY" {
            for a in &m.artifacts {
                dep_archives.insert(a.clone());
            }
        }
        push_libs(&m.link_libraries);
    }
    for sib in sibling_targets {
        if let Some(t) = targets.values().find(|t| t.name == *sib) {
            push_libs(&t.link_libraries);
        }
    }
    // `STATIC_LIBRARY` targets carry no `link.commandFragments` in CMake's
    // codemodel; pull any target-specific external libraries (e.g. `-lpthread`)
    // from the smallest executable or shared library that directly links it.
    if let Some(dep_consumer) = targets
        .values()
        .filter(|t| !t.link_libraries.is_empty() && t.dependencies.iter().any(|d| d == root_id))
        .min_by(|a, b| a.dependencies.len().cmp(&b.dependencies.len()).then(a.name.cmp(&b.name)))
    {
        push_libs(&dep_consumer.link_libraries);
    }
    Ok(Some(StaticLinkSpec {
        target: target.to_owned(),
        archive,
        dep_archives: dep_archives.into_iter().collect(),
        external_libs,
    }))
}

/// One top-level `CMake` build target covering a test-less slice, with all
/// transitive member targets and compiled units in its link closure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SliceTarget {
    pub name: String,
    pub members: Vec<String>,
    pub units: BTreeSet<String>,
}

/// For a test-less slice whose selected units are `selected_units` (relative to
/// `root`), finds every codemodel target that compiles at least one selected
/// unit, computes its transitive link closure, and returns the minimal set of
/// root targets whose closures cover all matched targets, each paired with its
/// full transitive closure units.
pub fn slice_closures(
    targets: &BTreeMap<String, TargetInfo>,
    source_dir: &Path,
    root: &Path,
    selected_units: &BTreeSet<String>,
) -> Result<Vec<SliceTarget>, String> {
    let mut matched_ids: BTreeSet<&str> = BTreeSet::new();
    for (id, info) in targets {
        if info.compiled.is_empty() {
            continue;
        }
        for s in &info.compiled {
            if let Ok(rel) = root_relative(s, source_dir, root)
                && selected_units.contains(&rel)
            {
                matched_ids.insert(id.as_str());
                break;
            }
        }
    }
    if matched_ids.is_empty() {
        return Err("codemodel has no build target compiling any selected unit".to_owned());
    }
    // Expand transitive closure for each matched target, then drop any matched
    // target strictly subsumed by another matched target's closure so make runs
    // only the top-level targets covering the slice.
    let mut closures_by_name: BTreeMap<String, (BTreeSet<String>, BTreeSet<String>)> =
        BTreeMap::new();
    for id in &matched_ids {
        let root_name = &targets[*id].name;
        let members = closure(targets, root_name)?;
        let member_names: BTreeSet<String> = members.iter().map(|t| t.name.clone()).collect();
        let mut units = BTreeSet::new();
        for t in &members {
            for s in &t.compiled {
                if let Ok(rel) = root_relative(s, source_dir, root) {
                    units.insert(rel);
                }
            }
        }
        closures_by_name.insert(root_name.clone(), (member_names, units));
    }
    let mut roots = Vec::new();
    for (name, (members, units)) in &closures_by_name {
        let subsumed = closures_by_name
            .iter()
            .any(|(other, (other_members, _))| other != name && other_members.contains(name));
        if !subsumed {
            roots.push(SliceTarget {
                name: name.clone(),
                members: members.iter().cloned().collect(),
                units: units.clone(),
            });
        }
    }
    if roots.is_empty() {
        // Mutual dependency cycle fallback: keep all matched targets in name order.
        for (name, (members, units)) in closures_by_name {
            roots.push(SliceTarget { name, members: members.into_iter().collect(), units });
        }
    }
    Ok(roots)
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

    #[test]
    fn static_link_spec_collects_closure_archives_and_external_libs() {
        let mk = |name: &str, ty: &str, deps: &[&str], arts: &[&str], libs: &[&str]| {
            let mut fields = vec![
                ("name", Value::Str(name.to_owned())),
                ("type", Value::Str(ty.to_owned())),
                (
                    "dependencies",
                    Value::Array(
                        deps.iter()
                            .map(|d| obj(vec![("id", Value::Str((*d).to_owned()))]))
                            .collect(),
                    ),
                ),
                (
                    "artifacts",
                    Value::Array(
                        arts.iter()
                            .map(|a| obj(vec![("path", Value::Str((*a).to_owned()))]))
                            .collect(),
                    ),
                ),
            ];
            if !libs.is_empty() {
                let frags = libs
                    .iter()
                    .map(|l| {
                        obj(vec![
                            ("fragment", Value::Str((*l).to_owned())),
                            ("role", Value::Str("libraries".to_owned())),
                        ])
                    })
                    .collect();
                fields.push(("link", obj(vec![("commandFragments", Value::Array(frags))])));
            }
            parse_target(&obj(fields)).unwrap()
        };
        let targets: BTreeMap<String, TargetInfo> = [
            (
                "core#",
                mk(
                    "LLVMCore",
                    "STATIC_LIBRARY",
                    &["sup#", "rem#", "tg#"],
                    &["lib/libLLVMCore.a"],
                    &[],
                ),
            ),
            (
                "sup#",
                mk("LLVMSupport", "STATIC_LIBRARY", &["dem#"], &["lib/libLLVMSupport.a"], &[]),
            ),
            ("dem#", mk("LLVMDemangle", "STATIC_LIBRARY", &[], &["lib/libLLVMDemangle.a"], &[])),
            (
                "rem#",
                mk("LLVMRemarks", "STATIC_LIBRARY", &["sup#"], &["lib/libLLVMRemarks.a"], &[]),
            ),
            ("tg#", mk("intrinsics_gen", "UTILITY", &[], &[], &[])),
            (
                "tests#",
                mk(
                    "SupportTests",
                    "EXECUTABLE",
                    &["sup#"],
                    &["bin/SupportTests"],
                    &[
                        "../../lib/libLLVMSupport.a",
                        "-Wl,-rpath,$ORIGIN",
                        "-lrt -ldl",
                        "-lm",
                        "/usr/lib/libz.so.1",
                    ],
                ),
            ),
            (
                "as#",
                mk(
                    "llvm-as",
                    "EXECUTABLE",
                    &["core#", "sup#"],
                    &["bin/llvm-as"],
                    &["../../lib/libLLVMCore.a", "-lpthread", "-lm"],
                ),
            ),
        ]
        .into_iter()
        .map(|(id, t)| (id.to_owned(), t))
        .collect();

        // Executables return None (make already links them).
        assert_eq!(static_link_spec(&targets, "SupportTests", &[]).unwrap(), None);

        let spec = static_link_spec(&targets, "LLVMCore", &["SupportTests".to_owned()])
            .unwrap()
            .expect("STATIC_LIBRARY must produce a StaticLinkSpec");
        assert_eq!(spec.target, "LLVMCore");
        assert_eq!(spec.archive, "lib/libLLVMCore.a");
        assert_eq!(
            spec.dep_archives,
            ["lib/libLLVMDemangle.a", "lib/libLLVMRemarks.a", "lib/libLLVMSupport.a"]
        );
        assert_eq!(spec.external_libs, ["-lrt", "-ldl", "-lm", "/usr/lib/libz.so.1", "-lpthread"]);
    }
}
