//! The migrated build of a target that owns generated files (WP-586 §3).
//!
//! `CMake` writes those files again in the migrated build directory, from
//! generators the migration does not touch. The judge compiles the migrated
//! copies instead: they lie apart, read-only, and a clang VFS overlay puts them
//! at the paths the units include. Configure puts the overlay into every listed
//! compile command, and a listed command without it is an error. The build's
//! environment gives it to every other clang the build starts. What takes
//! neither (another program, a command with an environment of its own) reads the
//! regenerated file; WP-586 §5 lists these cases. Only an object file that such
//! a compile leaves is found.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::fs;
use std::io::Write;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use slip_model::Digest;
use slip_model::hash::content_digest;
use slip_model::json::Value;
use slip_model::overlay::{Content, Overlay};

use crate::corpus::Layout;
use crate::corpus::build_env::BuildEnv;
use crate::corpus::closure::{TargetInfo, read_json};
use crate::corpus::generated::{GeneratedRun, read_regular};
use crate::corpus::migrate::say;
use crate::corpus::rename::vfs_overlay;
use crate::corpus::support_tests::{Built, Run, Side, checked, run_to_log};
use crate::transform::run::read_commands;

/// Refuses a copy reached through a link too: the overlay names the files as the
/// build's commands do.
fn check(path: &Path, expected: Digest) -> Result<(), String> {
    if content_digest(&read_regular(path)?) != expected {
        return Err(format!("{} does not have the bytes the migration wrote", path.display()));
    }
    Ok(())
}

fn make_dir(dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))
}

fn seal(path: &Path) -> Result<(), String> {
    let mut mode = fs::metadata(path)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?
        .permissions();
    mode.set_readonly(true);
    fs::set_permissions(path, mode).map_err(|e| format!("cannot seal {}: {e}", path.display()))
}

/// A writable copy of `src`, which must have the content `pre`: `patch` says
/// more than which file it changes when the file is read-only.
fn copy_checked(src: &Path, dst: &Path, pre: Digest) -> Result<(), String> {
    let bytes = read_regular(src)?;
    if content_digest(&bytes) != pre {
        return Err(format!("{} is not the file the migration read", src.display()));
    }
    make_dir(dst.parent().unwrap_or(dst))?;
    fs::write(dst, bytes).map_err(|e| format!("cannot write {}: {e}", dst.display()))
}

/// Whether `patch` changes exactly `names`, in that order, as unified hunks.
/// The hunks are skipped by their line counts: a changed C++ line can itself
/// look like a file header.
fn check_headers<'a>(patch: &[u8], names: impl Iterator<Item = &'a str>) -> Result<(), String> {
    let count = |range: &str| -> Result<usize, String> {
        match range.split_once(',') {
            None => Ok(1),
            Some((_, n)) => n.parse().map_err(|_| "a hunk without a line count".to_owned()),
        }
    };
    let mut lines = patch.split_inclusive(|&b| b == b'\n').peekable();
    for name in names {
        let suffix = if name.contains(' ') { "\t" } else { "" };
        for mark in ["--- ", "+++ "] {
            if lines.next() != Some(format!("{mark}{name}{suffix}\n").as_bytes()) {
                return Err(format!("expected the change of {name}"));
            }
        }
        while let Some(hunk) = lines.next_if(|line| line.starts_with(b"@@ ")) {
            let (old, new) = std::str::from_utf8(hunk)
                .ok()
                .and_then(|s| s.strip_prefix("@@ -"))
                .and_then(|s| s.strip_suffix(" @@\n"))
                .and_then(|s| s.split_once(" +"))
                .ok_or_else(|| format!("a malformed hunk of {name}"))?;
            let (mut before, mut after) = (count(old)?, count(new)?);
            while before != 0 || after != 0 {
                match lines.next().and_then(|line| line.first()) {
                    Some(b' ') if before > 0 && after > 0 => {
                        before -= 1;
                        after -= 1;
                    }
                    Some(b'-') if before > 0 => before -= 1,
                    Some(b'+') if after > 0 => after -= 1,
                    _ => return Err(format!("a malformed hunk of {name}")),
                }
                lines.next_if(|line| *line == b"\\ No newline at end of file\n");
            }
        }
    }
    if lines.next().is_some() {
        return Err("it changes a further file".to_owned());
    }
    Ok(())
}

/// Applies `patch` in `dir`: every hunk at its own lines, or an error.
fn apply_exactly(
    run: &Run<'_>,
    side: &Side,
    dir: &Path,
    patch: &Path,
    n: usize,
    what: &str,
) -> Result<(), String> {
    let log = side.file(&format!("patch{n}.log"));
    let status = run_to_log(
        Command::new(&run.tools.patch)
            .args(["-p0", "--forward", "--batch", "--no-backup-if-mismatch"])
            .args(["--unified", "--fuzz=0", "-d"])
            .arg(dir)
            .arg("-i")
            .arg(patch),
        "patch",
        &log,
    )?;
    checked(status, &format!("applying {what}"), &log)?;
    let text =
        fs::read_to_string(&log).map_err(|e| format!("cannot read {}: {e}", log.display()))?;
    // `patch` succeeds at an offset, and says so.
    match text.lines().find(|line| !line.starts_with("patching file ")) {
        Some(line) => Err(format!("{what} does not apply exactly: {line}")),
        None => Ok(()),
    }
}

/// The files the overlay changes, by corpus-relative name.
fn changes<'a>(
    root: &Path,
    overlay: &'a Overlay,
    inputs: &BTreeMap<String, Digest>,
) -> Result<BTreeMap<&'a str, (Content, Content)>, String> {
    let mut changed = BTreeMap::new();
    for f in overlay.files.iter().filter(|f| f.pre != f.post) {
        let path = Path::new(OsStr::from_bytes(&f.path));
        let name = path
            .strip_prefix(root)
            .ok()
            .and_then(Path::to_str)
            .filter(|s| s.starts_with("src/") || inputs.contains_key(*s))
            .ok_or_else(|| format!("the migration writes {}", path.display()))?;
        changed.insert(name, (f.pre, f.post));
    }
    Ok(changed)
}

/// Where a side's sealed copies lie.
fn stage(side: &Side) -> PathBuf {
    side.file("tmp").join("frozen")
}

/// The path of `side`'s overlay. It goes into `CMake`'s flag variables and into
/// clang's `CCC_OVERRIDE_OPTIONS`, which clang splits at every space and which
/// has no quoting.
fn overlay_path(side: &Side) -> Result<String, String> {
    let path = stage(side).join("overlay.json");
    path.to_str()
        .filter(|p| p.bytes().all(|b| b.is_ascii_alphanumeric() || b"/._+-".contains(&b)))
        .map(str::to_owned)
        .ok_or_else(|| {
            format!(
                "the VFS overlay's path `{}` has a space or another character that clang's \
                 CCC_OVERRIDE_OPTIONS or a CMake flag cannot carry: run the target in another \
                 directory",
                path.display()
            )
        })
}

/// The sealed copies of a side's generated files and the overlay over them.
pub(crate) struct Frozen {
    vfs: String,
    digest: Digest,
    files: BTreeMap<PathBuf, Digest>,
}

impl Frozen {
    /// Applies the migration's patch to `side`'s fresh copy: the sources in
    /// place, the generated files as sealed copies beside it.
    pub(crate) fn apply(
        run: &Run<'_>,
        side: &Side,
        patch: &Path,
        generated: &GeneratedRun,
    ) -> Result<Self, String> {
        // Nothing compiled before the overlay can be in a build tree that does
        // not exist yet.
        let build = side.layout().build;
        if build.symlink_metadata().is_ok() {
            return Err(format!("{} exists before the migrated build", build.display()));
        }
        let vfs = overlay_path(side)?;
        let what = "the migration's final.patch";
        let overlay = generated.overlay.as_ref().ok_or("the migration wrote no overlay")?;
        let changed = changes(&generated.root, overlay, &generated.inputs)?;
        let text = fs::read(patch).map_err(|e| format!("cannot read {}: {e}", patch.display()))?;
        check_headers(&text, changed.keys().copied())
            .map_err(|e| format!("{what} is not the change the migration recorded: {e}"))?;
        let stage = stage(side);
        make_dir(&side.file("tmp"))?;
        fs::create_dir(&stage).map_err(|e| format!("cannot create {}: {e}", stage.display()))?;
        for (name, pre) in &generated.inputs {
            copy_checked(&generated.root.join(name), &stage.join(name), *pre)?;
        }
        for (name, (pre, _)) in changed.iter().filter(|(name, _)| name.starts_with("src/")) {
            copy_checked(&side.file(name), &stage.join(name), pre.content)?;
        }
        apply_exactly(run, side, &stage, patch, 1, what)?;
        let mut sealed = generated.inputs.clone();
        for (name, (_, post)) in &changed {
            let copy = stage.join(name);
            check(&copy, post.content)?;
            if let Some(digest) = sealed.get_mut(*name) {
                *digest = post.content;
            } else {
                fs::rename(&copy, side.file(name))
                    .map_err(|e| format!("cannot install {name}: {e}"))?;
            }
        }
        let mut files = BTreeMap::new();
        let mut mappings = Vec::new();
        for (name, digest) in sealed {
            let copy = stage.join(&name);
            seal(&copy)?;
            mappings.push((side.file(&name).as_os_str().as_bytes().to_vec(), copy.clone()));
            files.insert(copy, digest);
        }
        let bytes = vfs_overlay(&mappings)?;
        fs::write(&vfs, &bytes).map_err(|e| format!("cannot write {vfs}: {e}"))?;
        seal(Path::new(&vfs))?;
        Ok(Self { vfs, digest: content_digest(bytes.as_bytes()), files })
    }

    /// The configure arguments that put the overlay into every compile command.
    fn flags(&self) -> Vec<String> {
        ["C", "CXX", "ASM"]
            .iter()
            .map(|lang| format!("-DCMAKE_{lang}_FLAGS:STRING=-ivfsoverlay {}", self.vfs))
            .collect()
    }

    /// The build's environment, which puts the overlay at the end of the command
    /// line of every clang driver, listed or not: the last overlay counts.
    fn env(&self, run: &Run<'_>, side: &Side) -> Result<BuildEnv, String> {
        let edits = format!("+-ivfsoverlay +{}", self.vfs);
        Ok(run.env(&side.file("tmp"))?.overriding_clang(&edits))
    }

    /// Whether the build tree's listed commands compile the sealed copies: they
    /// and the overlay have their bytes, every listed command (an assembler one
    /// too) is one of the corpus's compilers with this overlay and no other, and
    /// every object file is the output of such a command.
    fn verify(&self, run: &Run<'_>, layout: &Layout) -> Result<(), String> {
        check(Path::new(&self.vfs), self.digest)?;
        for (file, digest) in &self.files {
            check(file, *digest)?;
        }
        let database = layout.database();
        let db = fs::read_to_string(&database)
            .map_err(|e| format!("cannot read {}: {e}", database.display()))?;
        let commands =
            read_commands(&db).map_err(|e| format!("invalid {}: {e}", database.display()))?;
        for (_, args) in &commands {
            self.verify_command(run, args)
                .map_err(|e| format!("{e} in the compile command `{}`", args.join(" ")))?;
        }
        let db = read_json(&database)?;
        let outputs: BTreeSet<PathBuf> = db
            .as_array()
            .unwrap_or_default()
            .iter()
            .filter_map(|e| e.get("output").and_then(Value::as_str))
            .map(|o| layout.build.join(o))
            .collect();
        let mut objects = Vec::new();
        object_files(&layout.build, &mut objects)?;
        match objects.iter().find(|o| !outputs.contains(*o)) {
            Some(o) => Err(format!("no listed compile command writes {}", o.display())),
            None => Ok(()),
        }
    }

    fn verify_command(&self, run: &Run<'_>, args: &[String]) -> Result<(), String> {
        let compiler = Path::new(&args[0]);
        if compiler != run.tools.cc && compiler != run.tools.cxx {
            return Err("a compiler that is not the corpus's".to_owned());
        }
        if let Some(a) = args.iter().find(|a| is_indirect(a)) {
            return Err(format!("`{a}` hides arguments"));
        }
        let mut overlays = args.iter().enumerate().filter(|(_, a)| a.contains("vfsoverlay"));
        let (Some((i, _)), None) = (overlays.next(), overlays.next()) else {
            return Err("not exactly one VFS overlay".to_owned());
        };
        if args.get(i + 1) != Some(&self.vfs) {
            return Err("another VFS overlay than the frozen files'".to_owned());
        }
        Ok(())
    }
}

/// Whether a compiler argument names a file of further arguments, or a driver
/// mode in which the overlay's flag is another one. A path of the corpus may have
/// any of these in it.
fn is_indirect(arg: &str) -> bool {
    ["@", "--config", "--driver-mode"].iter().any(|start| arg.starts_with(start))
}

/// Every object file under `dir`.
fn object_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let bad = |e: std::io::Error| format!("cannot read {}: {e}", dir.display());
    for entry in fs::read_dir(dir).map_err(bad)? {
        let entry = entry.map_err(bad)?;
        let path = entry.path();
        if entry.file_type().map_err(bad)?.is_dir() {
            object_files(&path, out)?;
        } else if path.extension() == Some(OsStr::new("o")) {
            out.push(path);
        }
    }
    Ok(())
}

/// Only clang has the overlay flag. Another compiler is refused by name before
/// anything is configured.
fn check_clang(run: &Run<'_>) -> Result<(), String> {
    for compiler in [&run.tools.cc, &run.tools.cxx] {
        let out = Command::new(compiler)
            .arg("--version")
            .output()
            .map_err(|e| format!("cannot run {}: {e}", compiler.display()))?;
        if !out.status.success() || !String::from_utf8_lossy(&out.stdout).contains("clang version")
        {
            return Err(format!(
                "{} is not clang: the target's generated files cannot be built with it",
                compiler.display()
            ));
        }
    }
    Ok(())
}

/// The steps from the migration's patch to a build, for a target with
/// generated files of its own and for one without: the latter's are
/// [`Run`]'s, unchanged.
pub(crate) struct MigratedSide<'a> {
    run: &'a Run<'a>,
    side: &'a Side,
    frozen: Option<Frozen>,
}

impl<'a> MigratedSide<'a> {
    /// A fresh copy of the sources with the migration's patch applied.
    pub(crate) fn copy_and_apply(
        run: &'a Run<'a>,
        side: &'a Side,
        patch: &Path,
        generated: Option<&GeneratedRun>,
        out: &mut dyn Write,
    ) -> Result<Self, String> {
        if generated.is_some() {
            overlay_path(side)?;
            check_clang(run)?;
        }
        run.copy(side)?;
        let frozen = match generated {
            None => {
                run.apply(side, patch, 1, "the migration's final.patch")?;
                None
            }
            Some(g) => {
                let frozen = Frozen::apply(run, side, patch, g)?;
                say(
                    out,
                    &format!(
                        "migrated: {} generated file(s) frozen, {} rewritten",
                        frozen.files.len(),
                        g.rewritten.len()
                    ),
                );
                Some(frozen)
            }
        };
        Ok(Self { run, side, frozen })
    }

    /// Applies a companion patch to the sources.
    pub(crate) fn apply(&self, patch: &Path, n: usize, what: &str) -> Result<(), String> {
        if self.frozen.is_some() {
            apply_exactly(self.run, self.side, &self.side.layout().src, patch, n, what)
        } else {
            self.run.apply(self.side, patch, n, what)
        }
    }

    pub(crate) fn configure(&self) -> Result<BTreeMap<String, TargetInfo>, String> {
        let Some(frozen) = &self.frozen else { return self.run.configure(self.side) };
        let env = frozen.env(self.run, self.side)?;
        let model = self.run.configure_with(self.side, &frozen.flags(), &env)?;
        frozen.verify(self.run, &self.side.layout())?;
        Ok(model)
    }

    pub(crate) fn build(&self, target: &str, units: &BTreeSet<String>) -> Result<Built, String> {
        let Some(frozen) = &self.frozen else { return self.run.build(self.side, target, units) };
        let env = frozen.env(self.run, self.side)?;
        let built = self.run.build_with(self.side, target, units, &env)?;
        frozen.verify(self.run, &self.side.layout())?;
        Ok(built)
    }
}

#[cfg(test)]
mod tests;
