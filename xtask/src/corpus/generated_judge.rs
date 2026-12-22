//! The generated-input support measurement compiles the same generated
//! bytes that Slip judged. `CMake` owns the new build directory and can
//! regenerate its own files there. The overlay's backing files live apart.
use super::{BTreeMap, Layout, Path, PathBuf, Run, Side, Value, content_digest, fs, read_json};
use crate::corpus::rename::vfs_overlay;
use crate::transform::run::read_commands;
use slip_model::Digest;
use slip_model::overlay::{Content, Overlay};
use std::os::unix::ffi::OsStrExt;

pub(super) struct Frozen {
    vfs: PathBuf,
    digest: Digest,
    files: BTreeMap<PathBuf, Digest>,
}

fn real(path: &Path) -> Result<PathBuf, String> {
    fs::canonicalize(path).map_err(|e| format!("cannot resolve {}: {e}", path.display()))
}

fn regular(path: &Path) -> Result<(), String> {
    if real(path)? != path || !path.is_file() {
        return Err(format!(
            "expected a regular file without symlink components at {}",
            path.display()
        ));
    }
    Ok(())
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    regular(path)?;
    fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))
}

fn check(path: &Path, expected: Digest) -> Result<(), String> {
    if content_digest(&read(path)?) != expected {
        return Err(format!("generated judge digest mismatch at {}", path.display()));
    }
    Ok(())
}

fn seal(path: &Path) -> Result<(), String> {
    let mut mode = fs::metadata(path).map_err(|e| e.to_string())?.permissions();
    mode.set_readonly(true);
    fs::set_permissions(path, mode).map_err(|e| format!("cannot seal {}: {e}", path.display()))
}

fn relative(name: &str) -> bool {
    !name.chars().any(char::is_control)
        && name.split('/').all(|p| !matches!(p, "" | "." | ".." | ".git"))
}

fn manifest(doc: &Value) -> Result<BTreeMap<String, Digest>, String> {
    let mut files = BTreeMap::new();
    for row in doc.as_array().ok_or("expected a generated input list")? {
        let name = row.get("path").and_then(Value::as_str).ok_or("missing generated path")?;
        let digest = row
            .get("pre")
            .and_then(Value::as_str)
            .and_then(Digest::from_hex)
            .ok_or_else(|| format!("invalid generated digest for {name}"))?;
        if !relative(name)
            || !(name.starts_with("build/include/") || name.starts_with("build/lib/"))
            || files.insert(name.to_owned(), digest).is_some()
        {
            return Err(format!("unexpected or repeated generated path: {name}"));
        }
    }
    if files.is_empty() {
        return Err("empty generated input list".into());
    }
    Ok(files)
}

// A private patch root contains only the manifest and the changed source
// files. Require both headers, in the same order as the OVLY file table.
// GNU patch is confined to unified diffs with zero fuzz. Even if it finds
// an offset, the complete result must still match the post-image digest.
fn headers<'a>(patch: &[u8], names: impl Iterator<Item = &'a str>) -> Result<(), String> {
    // Skip hunk bodies by their declared line counts. A C++ decrement or
    // increment can itself look like another "--- " or "+++ " file header.
    let count = |range: &str| -> Result<usize, String> {
        match range.split_once(',') {
            None => Ok(1),
            Some((_, n)) => n.parse().map_err(|_| "invalid hunk count".into()),
        }
    };
    let mut lines = patch.split_inclusive(|&b| b == b'\n').peekable();
    for name in names {
        let suffix = if name.contains(' ') { "\t" } else { "" };
        for mark in ["--- ", "+++ "] {
            if lines.next() != Some(format!("{mark}{name}{suffix}\n").as_bytes()) {
                return Err(format!("unexpected generated patch header for {name}"));
            }
        }
        while lines.peek().is_some_and(|line| line.starts_with(b"@@ ")) {
            let (old, new) = std::str::from_utf8(lines.next().unwrap())
                .ok()
                .and_then(|s| s.strip_prefix("@@ -"))
                .and_then(|s| s.strip_suffix(" @@\n"))
                .and_then(|s| s.split_once(" +"))
                .ok_or("invalid generated hunk")?;
            let (mut before, mut after) = (count(old)?, count(new)?);
            while before != 0 || after != 0 {
                let mark =
                    lines.next().and_then(|line| line.first()).ok_or("truncated generated hunk")?;
                match mark {
                    b' ' if before > 0 && after > 0 => {
                        before -= 1;
                        after -= 1;
                    }
                    b'-' if before > 0 => before -= 1,
                    b'+' if after > 0 => after -= 1,
                    _ => return Err("invalid generated hunk body".into()),
                }
                lines.next_if(|line| *line == b"\\ No newline at end of file\n");
            }
        }
    }
    if lines.next().is_some() {
        return Err("unexpected extra file in generated patch".into());
    }
    Ok(())
}

fn copy_checked(src: &Path, dst: &Path, pre: Digest) -> Result<(), String> {
    regular(src)?;
    fs::create_dir_all(dst.parent().ok_or("missing staging directory")?)
        .map_err(|e| format!("cannot stage {}: {e}", dst.display()))?;
    fs::copy(src, dst).map_err(|e| format!("cannot copy {}: {e}", src.display()))?;
    check(dst, pre)
}

fn changes<'a>(
    root: &Path,
    overlay: &'a Overlay,
    frozen: &BTreeMap<String, Digest>,
) -> Result<BTreeMap<&'a str, (Content, Content)>, String> {
    let mut changed = BTreeMap::new();
    for f in &overlay.files {
        let path = Path::new(std::ffi::OsStr::from_bytes(&f.path));
        let rel = path.strip_prefix(root).ok().and_then(Path::to_str);
        if let Some(id) = rel.and_then(|name| frozen.get(name))
            && f.pre.content != *id
        {
            return Err(format!("generated input disagrees with OVLY: {}", path.display()));
        }
        if f.pre == f.post {
            continue;
        }
        let name = rel
            .filter(|s| relative(s) && (s.starts_with("src/") || frozen.contains_key(*s)))
            .ok_or_else(|| format!("unexpected changed OVLY path: {}", path.display()))?;
        changed.insert(name, (f.pre, f.post));
    }
    if changed.is_empty() {
        return Err("nonempty patch has no changed OVLY file".into());
    }
    Ok(changed)
}

impl Frozen {
    pub(super) fn len(&self) -> usize {
        self.files.len()
    }

    pub(super) fn apply(run: &Run<'_>, side: &Side, patch: &Path) -> Result<Self, String> {
        let work = real(patch.parent().ok_or("missing migration work directory")?)?;
        let patch = work.join("final.patch");
        let summary = read_json(&work.join("summary.json"))?;
        let (overlay, id) = Overlay::from_bytes_with_id(&read(&work.join("generated.ovly"))?)
            .map_err(|e| format!("invalid generated OVLY: {e}"))?;
        if summary.get("overlay").and_then(Value::as_str).and_then(Digest::from_hex) != Some(id) {
            return Err("generated OVLY disagrees with the published migration".into());
        }
        let mut inputs = manifest(&read_json(&work.join("generated-inputs.json"))?)?;
        let root = real(&run.shared.dir)?;
        let migrated = real(&side.dir)?;
        let stage = migrated.join("tmp/frozen");
        let changed = changes(&root, &overlay, &inputs)?;
        headers(&read(&patch)?, changed.keys().copied())?;
        fs::create_dir_all(stage.parent().unwrap()).map_err(|e| e.to_string())?;
        fs::create_dir(&stage).map_err(|e| format!("cannot create {}: {e}", stage.display()))?;
        for (name, pre) in &inputs {
            copy_checked(&root.join(name), &stage.join(name), *pre)?;
        }
        for (name, (pre, _)) in &changed {
            if name.starts_with("src/") {
                copy_checked(&migrated.join(name), &stage.join(name), pre.content)?;
            }
        }
        run.apply_at(side, &stage, &patch, 1, "the corpus-relative migration patch", true)?;
        for (&name, (_, post)) in &changed {
            let file = stage.join(name);
            check(&file, post.content)?;
            if let Some(input) = inputs.get_mut(name) {
                *input = post.content;
            } else {
                let dst = migrated.join(name);
                regular(&dst)?;
                fs::rename(&file, &dst).map_err(|e| format!("cannot install {name}: {e}"))?;
            }
        }
        Self::write(&migrated, &stage, inputs)
    }

    fn write(
        migrated: &Path,
        stage: &Path,
        inputs: BTreeMap<String, Digest>,
    ) -> Result<Self, String> {
        let mut files = BTreeMap::new();
        let mut mappings = Vec::new();
        for (name, digest) in inputs {
            let path = stage.join(&name);
            check(&path, digest)?;
            seal(&path)?;
            mappings.push((migrated.join(&name).as_os_str().as_bytes().to_vec(), path.clone()));
            files.insert(path, digest);
        }
        let vfs = stage.join("overlay.json");
        let bytes = vfs_overlay(&mappings)?;
        fs::write(&vfs, &bytes).map_err(|e| format!("cannot write {}: {e}", vfs.display()))?;
        seal(&vfs)?;
        Ok(Self { vfs, digest: content_digest(bytes.as_bytes()), files })
    }

    pub(super) fn flags(&self) -> Result<Vec<String>, String> {
        let path = self.vfs.to_str().ok_or("generated overlay requires a UTF-8 path")?;
        if !path.bytes().all(|b| b.is_ascii_alphanumeric() || b"/._+- ".contains(&b)) {
            return Err(format!("unsafe CMake flag path: {path}"));
        }
        Ok(["C", "CXX"]
            .into_iter()
            .map(|lang| format!("-DCMAKE_{lang}_FLAGS:STRING=-ivfsoverlay \"{path}\""))
            .collect())
    }

    // Check after configure and after each build. A flag dropped by a
    // subproject, a stale database or a changed backing file fails the judge.
    pub(super) fn verify(&self, layout: &Layout) -> Result<(), String> {
        check(&self.vfs, self.digest)?;
        for (file, digest) in &self.files {
            check(file, *digest)?;
        }
        let db = fs::read_to_string(layout.database())
            .map_err(|e| format!("cannot read generated build database: {e}"))?;
        let mut checked = 0;
        for (_, args) in read_commands(&db)? {
            let file =
                args.windows(2).find(|p| p[0] == "-c").map_or("unknown input", |p| p[1].as_str());
            if matches!(
                Path::new(file).extension().and_then(|s| s.to_str()),
                Some("s" | "S" | "asm")
            ) {
                continue;
            }
            let mut overlays =
                args.iter().enumerate().filter(|(_, s)| s.starts_with("-ivfsoverlay"));
            let ok = overlays.next().is_some_and(|(i, s)| {
                s == "-ivfsoverlay" && args.get(i + 1).map(Path::new) == Some(self.vfs.as_path())
            });
            if !ok || overlays.next().is_some() {
                return Err(format!("missing or competing generated overlay for {file}"));
            }
            checked += 1;
        }
        if checked == 0 {
            return Err("no generated C/C++ compile commands".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::corpus::{
        Corpus,
        build_env::Jobserver,
        support_tests::{self, Reaper, Tools},
    };
    use slip_model::overlay::{OverlayFile, OverlaySpan};

    fn input(name: &str, text: &str) -> Value {
        support_tests::obj(vec![
            ("path", Value::Str(name.to_owned())),
            ("pre", Value::Str(content_digest(text.as_bytes()).to_string())),
        ])
    }

    #[test]
    fn generated_judge_rejects_escapes_unlisted_files_and_symlinks() {
        for name in [
            "/build/lib/f",
            "build/libs/f",
            "build/lib/",
            "build/lib/../f",
            "build/lib/a/./f",
            "build/lib//x",
            "src/file",
            "build/include/a\nb",
        ] {
            assert!(manifest(&Value::Array(vec![input(name, "")])).is_err(), "{name}");
        }
        let name = "build/lib/g.inc";
        let entry = input(name, "");
        headers(
            b"--- build/lib/g.inc\n+++ build/lib/g.inc\n@@ -1 +1 @@\n--- n;\n+++ n;\n",
            std::iter::once(name),
        )
        .unwrap();
        assert!(manifest(&Value::Array(vec![entry.clone(), entry])).is_err());
        assert!(headers(b"--- build/lib/g.inc\n+++ src/other\n", std::iter::once(name)).is_err());
        assert!(
            headers(
                b"--- build/lib/g.inc\n+++ build/lib/g.inc\n--- ../oops\n+++ ../oops\n",
                std::iter::once(name)
            )
            .is_err()
        );
        let scratch =
            crate::case_scratch::Scratch::in_absolute_test_root_or_temp("xtask-frozen-path", "")
                .unwrap();
        let f = scratch.path().join("regular");
        let link = scratch.path().join("link");
        fs::write(&f, b"").unwrap();
        std::os::unix::fs::symlink(&f, &link).unwrap();
        assert!(read(&link).is_err());
    }

    const GENERATED: &str = "build/include/tiny.inc";
    const UNCHANGED: &str = "build/lib/also.h";
    const SOURCE: &str = "src/expected.h";
    const PATCH: &str = "--- build/include/tiny.inc\n+++ build/include/tiny.inc\n@@ -1 +1 @@\n-#define VALUE 1\n+#define VALUE 2\n--- src/expected.h\n+++ src/expected.h\n@@ -1 +1 @@\n-#define EXPECTED 1\n+#define EXPECTED 2\n";

    fn fixture(root: &Path, shared: &Layout) {
        let mut files = Vec::new();
        let mut inputs = Vec::new();
        for (name, mac) in [(GENERATED, "VALUE"), (SOURCE, "EXPECTED"), (UNCHANGED, "FIXED")] {
            let file = shared.dir.join(name);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            let before = format!("#define {mac} 1\n");
            let after = format!("#define {mac} 2\n");
            fs::write(&file, &before).unwrap();
            if name != SOURCE {
                inputs.push(input(name, &before));
            }
            if name == UNCHANGED {
                continue;
            }
            let content =
                |s: &str| Content { size: s.len() as u64, content: content_digest(s.as_bytes()) };
            files.push(OverlayFile {
                path: real(&file).unwrap().as_os_str().as_bytes().to_vec(),
                pre: content(&before),
                post: content(&after),
                spans: vec![OverlaySpan {
                    pre_lo: 0,
                    pre_hi: before.len() as u64,
                    post_lo: 0,
                    post_hi: after.len() as u64,
                }],
            });
        }
        let overlay = Overlay {
            edits: Digest([1; 32]),
            files,
            spellings: Vec::new(),
            heads: Vec::new(),
            spelling_roles: Vec::new(),
            residue: Vec::new(),
        };
        let bytes = overlay.to_bytes();
        let (_, id) = Overlay::from_bytes_with_id(&bytes).unwrap();
        fs::write(root.join("generated.ovly"), bytes).unwrap();
        fs::write(
            root.join("generated-inputs.json"),
            slip_model::json::write_pretty(&Value::Array(inputs)).unwrap(),
        )
        .unwrap();
        fs::write(root.join("summary.json"), format!("{{\"overlay\":\"{id}\"}}")).unwrap();
        fs::write(root.join("final.patch"), PATCH).unwrap();
        fs::write(
            shared.src.join("CMakeLists.txt"),
            r##"cmake_minimum_required(VERSION 3.16)
project(frozen C CXX)
file(WRITE "${CMAKE_BINARY_DIR}/include/tiny.inc" "#error regenerated include\n")
file(WRITE "${CMAKE_BINARY_DIR}/lib/also.h" "#error regenerated header\n")
add_executable(tiny main.cpp check.c)
target_include_directories(tiny PRIVATE "${CMAKE_BINARY_DIR}")
"##,
        )
        .unwrap();
        let includes = "#include \"include/tiny.inc\"\n#include \"lib/also.h\"\n#include \"expected.h\"\n#if VALUE != 2 || EXPECTED != 2 || FIXED != 1\n#error wrong migrated image\n#endif\n";
        fs::write(
            shared.src.join("main.cpp"),
            format!("{includes}extern \"C\" int check(void);\nint main() {{ return check(); }}\n"),
        )
        .unwrap();
        fs::write(shared.src.join("check.c"), format!("{includes}int check(void) {{return 0;}}\n"))
            .unwrap();
    }

    #[test]
    fn generated_judge_clang_sees_the_frozen_post_image_in_both_languages() {
        let scratch =
            crate::case_scratch::Scratch::in_absolute_test_root_or_temp("xtask-frozen-cmake", "")
                .unwrap();
        let root = scratch.path();
        let shared = Layout::new(root, "tiny");
        fixture(root, &shared);
        let corpus = Corpus {
            name: "tiny".into(),
            kiln: "tiny".into(),
            url: String::new(),
            tag: String::new(),
            source_subdir: None,
            cxx_std: 17,
            build_type: "Debug".into(),
            c_compiler: "clang-19".into(),
            cxx_compiler: "clang++-19".into(),
            configure: vec![],
            generate: vec![],
            expected_unparsed: vec![],
            expected_excluded: vec![],
        };
        let search = std::env::var_os("PATH").unwrap_or_default();
        let runner = Run {
            corpus: &corpus,
            shared,
            tools: Tools::find(&corpus, Some(&search)).unwrap(),
            jobs: Jobserver::of_caller(None).unwrap(),
            path: search,
            work: root.to_owned(),
            test_timeout: support_tests::DEFAULT_TEST_TIMEOUT,
        };
        let side = Side { dir: root.join("migrated") };
        let _reaper = Reaper {
            chmod: runner.tools.chmod.clone(),
            sides: vec![side.clone()],
            kept: None,
            keep: false,
            done: false,
        };
        let patch = root.join("final.patch");
        runner.copy(&side).unwrap();
        fs::write(&patch, PATCH.replace("VALUE 2", "VALUE 3")).unwrap();
        let Err(error) = Frozen::apply(&runner, &side, &patch) else {
            panic!("accepted a wrong post-image")
        };
        assert!(error.contains("digest mismatch"), "{error}");
        runner.copy(&side).unwrap();
        fs::write(&patch, PATCH).unwrap();
        let frozen = Frozen::apply(&runner, &side, &patch).unwrap();
        let layout = side.layout();
        assert_eq!(frozen.len(), 2);
        assert_eq!(fs::read_to_string(side.file(SOURCE)).unwrap(), "#define EXPECTED 2\n");
        assert_eq!(
            fs::read_to_string(runner.shared.dir.join(SOURCE)).unwrap(),
            "#define EXPECTED 1\n"
        );
        assert_eq!(
            fs::read_to_string(runner.shared.dir.join(GENERATED)).unwrap(),
            "#define VALUE 1\n"
        );
        runner.seal(&side).unwrap();
        runner.configure_with(&side, &frozen.flags().unwrap()).unwrap();
        frozen.verify(&layout).unwrap();
        let built = runner.build(&side, "tiny", &std::collections::BTreeSet::new()).unwrap();
        assert!(built.ok, "{:?}", built.failures);
        frozen.verify(&layout).unwrap();
        assert!(fs::read_to_string(side.file(GENERATED)).unwrap().contains("#error regenerated"));
        let db = fs::read_to_string(layout.database()).unwrap();
        fs::write(layout.database(), db.replacen("-ivfsoverlay", "-Idropped", 1)).unwrap();
        assert!(frozen.verify(&layout).unwrap_err().contains("competing generated overlay"));
        fs::write(layout.database(), db).unwrap();
        let copy = frozen.files.keys().next().unwrap();
        fs::remove_file(copy).unwrap();
        fs::write(copy, "regenerated").unwrap();
        assert!(frozen.verify(&layout).unwrap_err().contains("digest mismatch"));
    }
}
