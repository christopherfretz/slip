//! The migrated build of a target that owns generated files (WP-586 §3).
//!
//! The build has rules that write those files, from generators the migration
//! does not touch. The judge compiles the migrated copies instead: they lie at
//! the owned paths themselves from before the first `make` to after the last
//! step, so that every compile that opens a file at its owned path reads the
//! frozen bytes; §5 has the exceptions.
//!
//! The [`Ledger`] is what proves it. After every step each file must be the one
//! the harness put there, untouched. That make leaves the rules of these files
//! alone is not trusted: the files' times see to it where `generated_stages` is
//! right, and where it is wrong the run ends with an error.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::fs;
use std::io::{self, ErrorKind, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant, SystemTime};

use slip_model::Digest;
use slip_model::hash::content_digest;
use slip_model::overlay::{Content, Overlay};

use crate::corpus::closure::{StaticLinkSpec, TargetInfo};
use crate::corpus::generated::{GeneratedRun, Stage, plain, read_regular};
use crate::corpus::migrate::say;
use crate::corpus::support_tests::{Built, Run, Side, TestRun, checked, run_to_log};

/// The targets of a build, by the codemodel's ids.
type Model = BTreeMap<String, TargetInfo>;

/// Refuses a file reached through a link too: the build has one name for it.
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

/// Applies `patch` in `dir`: every hunk at its own lines, or an error. Returns
/// the names of the files it changed, as `patch` prints them.
fn apply_exactly(
    run: &Run<'_>,
    side: &Side,
    dir: &Path,
    patch: &Path,
    n: usize,
    what: &str,
) -> Result<Vec<String>, String> {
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
    text.lines()
        .map(|line| {
            line.strip_prefix("patching file ")
                .map(str::to_owned)
                .ok_or_else(|| format!("{what} does not apply exactly: {line}"))
        })
        .collect()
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

/// Where a side's sealed copies lie, and what the harness writes to place them.
fn stage(side: &Side) -> PathBuf {
    side.file("tmp").join("frozen")
}

/// What the file system says of a file. A write, a new time, another file at the
/// path or a move of the file changes at least one of the fields, also after it
/// is undone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Stamp {
    device: u64,
    inode: u64,
    size: u64,
    /// Seconds and nanoseconds.
    mtime: (i64, i64),
    ctime: (i64, i64),
}

impl Stamp {
    fn of(path: &Path) -> io::Result<Self> {
        let m = path.symlink_metadata()?;
        Ok(Self {
            device: m.dev(),
            inode: m.ino(),
            size: m.size(),
            mtime: (m.mtime(), m.mtime_nsec()),
            ctime: (m.ctime(), m.ctime_nsec()),
        })
    }

    /// The names of the fields that differ in `other`.
    fn differences(&self, other: &Self) -> Vec<&'static str> {
        [
            ("device", self.device != other.device),
            ("inode", self.inode != other.inode),
            ("size", self.size != other.size),
            ("mtime", self.mtime != other.mtime),
            ("ctime", self.ctime != other.ctime),
        ]
        .into_iter()
        .filter_map(|(name, differs)| differs.then_some(name))
        .collect()
    }
}

/// The clock that the file system of a side stamps files with. It moves in
/// ticks of some milliseconds.
struct Clock {
    /// A file of its own, written to read the clock.
    file: PathBuf,
    stamp: fn(&Path) -> io::Result<Stamp>,
    patience: Duration,
}

impl Clock {
    fn new(dir: &Path) -> Self {
        Self { file: dir.join("clock"), stamp: Stamp::of, patience: Duration::from_secs(10) }
    }

    fn stamp(&self, path: &Path) -> Result<Stamp, String> {
        (self.stamp)(path).map_err(|e| format!("cannot read {}: {e}", path.display()))
    }

    fn now(&self) -> Result<Stamp, String> {
        write(&self.file, b"now")?;
        self.stamp(&self.file)
    }

    /// Waits until the clock is past `ctime`: what changes from here on gets
    /// another one.
    fn pass(&self, ctime: (i64, i64)) -> Result<(), String> {
        let start = Instant::now();
        while self.now()?.ctime <= ctime {
            if start.elapsed() > self.patience {
                return Err(format!(
                    "witness-failed: the clock of {}'s file system does not move past a file's \
                     ctime",
                    self.file.display()
                ));
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        Ok(())
    }

    /// Whether the file system moves a file's ctime on each change the ledger
    /// could not see otherwise. Tried on a file of its own.
    fn witness(&self) -> Result<(), String> {
        let file = self.file.with_file_name("witness");
        let away = self.file.with_file_name("witness-away");
        write(&file, b"witness")?;
        let moved = |from: &Path, to: &Path| {
            fs::rename(from, to).map_err(|e| format!("cannot move {}: {e}", from.display()))
        };
        let mut blind = Vec::new();
        let mut attempt = |what, change: &dyn Fn() -> Result<(), String>| -> Result<(), String> {
            let before = self.stamp(&file)?.ctime;
            self.pass(before)?;
            change()?;
            if self.stamp(&file)?.ctime == before {
                blind.push(what);
            }
            Ok(())
        };
        attempt("a write of the same bytes", &|| write(&file, b"witness"))?;
        attempt("a move away and back", &|| {
            moved(&file, &away)?;
            moved(&away, &file)
        })?;
        attempt("a write with the mtime set back", &|| {
            let mtime = modified(&file)?;
            write(&file, b"witness")?;
            set_modified(&file, mtime)
        })?;
        if blind.is_empty() {
            return Ok(());
        }
        Err(format!(
            "witness-failed: on {}'s file system the ctime does not show {}",
            file.display(),
            blind.join(", ")
        ))
    }
}

fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    fs::write(path, bytes).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

fn modified(path: &Path) -> Result<SystemTime, String> {
    fs::symlink_metadata(path)
        .and_then(|m| m.modified())
        .map_err(|e| format!("cannot read {}: {e}", path.display()))
}

fn set_modified(path: &Path, mtime: SystemTime) -> Result<(), String> {
    fs::File::options()
        .write(true)
        .open(path)
        .and_then(|f| f.set_modified(mtime))
        .map_err(|e| format!("cannot set the time of {}: {e}", path.display()))
}

/// The files of a side that no step may touch, by side-relative name, as they
/// were when the harness last wrote them.
#[derive(Default)]
struct Ledger {
    entries: BTreeMap<String, (Stamp, Digest)>,
}

impl Ledger {
    /// Enters the file `name`, which must have the content `digest`.
    fn enter(&mut self, side: &Side, name: &str, digest: Digest) -> Result<(), String> {
        let path = side.file(name);
        let stamp = Stamp::of(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        check(&path, digest)?;
        self.entries.insert(name.to_owned(), (stamp, digest));
        Ok(())
    }

    fn newest(&self) -> (i64, i64) {
        self.entries.values().map(|(stamp, _)| stamp.ctime).max().unwrap_or_default()
    }

    /// Whether every file is as it was entered; an error names `step`.
    fn verify(&self, side: &Side, step: &str) -> Result<(), String> {
        let (mut changed, mut missing) = (Vec::new(), Vec::new());
        for (name, (stamp, digest)) in &self.entries {
            let path = side.file(name);
            match Stamp::of(&path) {
                Ok(now) if now != *stamp => {
                    changed.push(format!("{name} ({})", stamp.differences(&now).join(", ")));
                }
                Ok(_) => {
                    if let Err(e) = check(&path, *digest) {
                        changed.push(format!("{name} ({e})"));
                    }
                }
                Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
                    missing.push(name.clone());
                }
                Err(e) => changed.push(format!("{name} ({e})")),
            }
        }
        let list = |code: &str, files: Vec<String>| {
            let more = match files.len().saturating_sub(8) {
                0 => String::new(),
                n => format!(" and {n} more"),
            };
            let shown: Vec<String> = files.into_iter().take(8).collect();
            (!shown.is_empty()).then(|| format!("{code}: {}{more}", shown.join(", ")))
        };
        let found: Vec<String> = [list("frozen-changed", changed), list("frozen-missing", missing)]
            .into_iter()
            .flatten()
            .collect();
        if found.is_empty() {
            return Ok(());
        }
        Err(format!("{} (found after {step})", found.join("; ")))
    }
}

/// The migrated files of a side: the generated ones with their sealed copies,
/// and the sources the patches changed.
pub(crate) struct Frozen {
    /// The generated files the units read, rewritten or not.
    files: BTreeMap<String, Digest>,
    sources: BTreeMap<String, Digest>,
    stages: Vec<Stage>,
    clock: Clock,
    ledger: Ledger,
}

impl Frozen {
    /// Applies the migration's patch to `side`'s fresh copy: the sources in
    /// place, the generated files as sealed copies beside it.
    fn apply(
        run: &Run<'_>,
        side: &Side,
        patch: &Path,
        generated: &GeneratedRun,
        stages: &[Stage],
    ) -> Result<Self, String> {
        // Nothing compiled before the files are placed can be in a build tree
        // that does not exist yet.
        let build = side.layout().build;
        if build.symlink_metadata().is_ok() {
            return Err(format!(
                "tree-not-fresh: {} exists before the migrated build",
                build.display()
            ));
        }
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
        let mut files = generated.inputs.clone();
        let mut sources = BTreeMap::new();
        for (name, (_, post)) in &changed {
            let copy = stage.join(name);
            check(&copy, post.content)?;
            if let Some(digest) = files.get_mut(*name) {
                *digest = post.content;
            } else {
                fs::rename(&copy, side.file(name))
                    .map_err(|e| format!("cannot install {name}: {e}"))?;
                sources.insert((*name).to_owned(), post.content);
            }
        }
        for name in files.keys() {
            seal(&stage.join(name))?;
        }
        let (clock, ledger) = (Clock::new(&stage), Ledger::default());
        Ok(Self { files, sources, stages: stages.to_vec(), clock, ledger })
    }

    /// Enters the sources into the ledger, after the last change of their modes.
    fn enter_sources(&mut self, side: &Side) -> Result<(), String> {
        for (name, digest) in &self.sources {
            self.ledger.enter(side, name, *digest)?;
        }
        Ok(())
    }

    /// Runs one step of the build between two looks at the ledger. The clock is
    /// past every entry before it starts, so nothing it changes can keep a ctime.
    fn step<T>(
        &self,
        side: &Side,
        what: &str,
        step: impl FnOnce() -> Result<T, String>,
    ) -> Result<T, String> {
        self.clock.pass(self.ledger.newest())?;
        let done = step()?;
        self.ledger.verify(side, what)?;
        Ok(done)
    }

    /// Puts the sealed copy of `name` at its path in the build tree and into the
    /// ledger. The file is a new one, so what still has an earlier one open
    /// cannot write to it.
    fn put(&mut self, side: &Side, name: &str, mtime: SystemTime) -> Result<(), String> {
        let digest = self.files[name];
        let bytes = read_regular(&stage(side).join(name))?;
        let (new, path) = (stage(side).join("placing"), side.file(name));
        write(&new, &bytes)?;
        set_modified(&new, mtime)?;
        make_dir(path.parent().unwrap_or(&path))?;
        fs::rename(&new, &path).map_err(|e| format!("cannot place {name}: {e}"))?;
        self.ledger.enter(side, name, digest)
    }

    /// Puts files at their paths with one time, the clock's.
    fn put_now(&mut self, side: &Side, names: &BTreeSet<String>) -> Result<(), String> {
        self.clock.now()?;
        let now = modified(&self.clock.file)?;
        names.iter().try_for_each(|name| self.put(side, name, now))
    }

    /// Places every file after configure. One that configure wrote keeps the
    /// time configure gave it: a newer one would make what a stage builds old.
    /// Returns the others, which the build has rules for.
    fn place(&mut self, side: &Side) -> Result<BTreeSet<String>, String> {
        let mut made = BTreeSet::new();
        for name in self.files.keys().cloned().collect::<Vec<_>>() {
            let path = side.file(&name);
            match path.symlink_metadata() {
                Ok(m) if m.is_file() => self.put(side, &name, modified(&path)?)?,
                Err(e) if e.kind() == ErrorKind::NotFound => {
                    made.insert(name);
                }
                Ok(_) => return Err(format!("configure made {name}, which is no regular file")),
                Err(e) => return Err(format!("cannot read {}: {e}", path.display())),
            }
        }
        self.put_now(side, &made)?;
        Ok(made)
    }

    /// The files of `made` that get a new time after each stage.
    fn staged(&self, made: &BTreeSet<String>) -> Result<Vec<BTreeSet<String>>, String> {
        let mut rest = made.clone();
        let mut out = Vec::new();
        for (i, stage) in self.stages.iter().enumerate() {
            let Some(paths) = &stage.files else {
                out.push(std::mem::take(&mut rest));
                continue;
            };
            let covers = |path: &String, name: &String| Path::new(name).starts_with(path);
            if let Some(path) = paths.iter().find(|p| !made.iter().any(|name| covers(p, name))) {
                return Err(format!(
                    "`generated_stages`: stage {} names {path}, and no file there is read by a \
                     unit and written by the build after configure",
                    i + 1
                ));
            }
            let (own, later) =
                rest.into_iter().partition(|name| paths.iter().any(|p| covers(p, name)));
            rest = later;
            out.push(own);
        }
        Ok(out)
    }

    /// Everything up to the first build: configure, the files at their paths,
    /// the stages.
    fn prepare(
        &mut self,
        run: &Run<'_>,
        side: &Side,
        out: &mut dyn Write,
    ) -> Result<Model, String> {
        self.clock.witness()?;
        self.enter_sources(side)?;
        let model = self.step(side, "configure", || run.configure(side))?;
        let made = self.place(side)?;
        say(
            out,
            &format!(
                "migrated: {} frozen file(s) placed over configure's, {} for rules of the build",
                self.files.len() - made.len(),
                made.len()
            ),
        );
        for (i, files) in self.staged(&made)?.into_iter().enumerate() {
            let n = i + 1;
            let goals = self.stages[i].build.clone();
            let log = side.file(&format!("stage{n}.log"));
            let what = format!("stage {n}, `make {}`", goals.join(" "));
            let status = self.step(side, &what, || {
                run_to_log(
                    run.env(&side.file("tmp"))?
                        .command(&run.tools.make)
                        .args(["-k", "--output-sync=target"])
                        .args(&goals)
                        .current_dir(side.layout().build),
                    "make",
                    &log,
                )
            })?;
            // A build that needs what is missing here fails by itself.
            let end = if status.success() { "ok" } else { "FAILED" };
            say(out, &format!("migrated: {what}: {end}, the log is {}", log.display()));
            self.put_now(side, &files)?;
        }
        Ok(model)
    }
}

/// A side with the migration's patch applied and nothing configured, for a
/// target with generated files of its own and for one without: the latter's
/// steps are [`Run`]'s, unchanged.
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
        stages: &[Stage],
        out: &mut dyn Write,
    ) -> Result<Self, String> {
        run.copy(side)?;
        let frozen = match generated {
            None => {
                run.apply(side, patch, 1, "the migration's final.patch")?;
                None
            }
            Some(g) => {
                let frozen = Frozen::apply(run, side, patch, g, stages)?;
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
    pub(crate) fn apply(&mut self, patch: &Path, n: usize, what: &str) -> Result<(), String> {
        let Some(frozen) = &mut self.frozen else {
            return self.run.apply(self.side, patch, n, what);
        };
        let src = self.side.layout().src;
        for name in apply_exactly(self.run, self.side, &src, patch, n, what)? {
            // `patch` quotes an unusual name, and says more of a renamed file.
            if !plain(&name) {
                return Err(format!("{what} changes {name}, which is no plain path"));
            }
            let digest = content_digest(&read_regular(&src.join(&name))?);
            frozen.sources.insert(format!("src/{name}"), digest);
        }
        Ok(())
    }

    /// Makes the sources read-only, configures, and gives `steps` the only
    /// access there is to the migrated side's builds. The ledger is checked
    /// after each of its steps, and once more before this returns: `steps`
    /// writes no result.
    pub(crate) fn build<T>(
        self,
        out: &mut dyn Write,
        steps: impl FnOnce(&Builds<'_>, &Model, &mut dyn Write) -> Result<T, String>,
    ) -> Result<T, String> {
        let Self { run, side, mut frozen } = self;
        run.seal(side)?;
        let model = match &mut frozen {
            None => run.configure(side)?,
            Some(frozen) => frozen.prepare(run, side, out)?,
        };
        let builds = Builds { run, side, frozen };
        let done = steps(&builds, &model, out)?;
        builds.step("the last step", || Ok(()))?;
        Ok(done)
    }
}

/// The builds, links and test runs of a configured migrated side whose frozen
/// files are in place.
pub(crate) struct Builds<'a> {
    run: &'a Run<'a>,
    side: &'a Side,
    frozen: Option<Frozen>,
}

impl Builds<'_> {
    fn step<T>(&self, what: &str, step: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
        match &self.frozen {
            None => step(),
            Some(frozen) => frozen.step(self.side, what, step),
        }
    }

    /// [`Run::build`].
    pub(crate) fn build(&self, target: &str, units: &BTreeSet<String>) -> Result<Built, String> {
        self.step(&format!("the build of {target}"), || self.run.build(self.side, target, units))
    }

    /// [`Run::link_static_target`].
    pub(crate) fn link_static_target(
        &self,
        spec: &StaticLinkSpec,
        built: &mut Built,
    ) -> Result<u64, String> {
        self.step(&format!("the link of {}", spec.target), || {
            self.run.link_static_target(self.side, spec, built)
        })
    }

    /// [`Run::run_tests`].
    pub(crate) fn run_tests(
        &self,
        target: &str,
        binary: &Path,
        n: usize,
    ) -> Result<TestRun, String> {
        self.step(&format!("the tests of {target}"), || {
            self.run.run_tests(self.side, target, binary, n)
        })
    }
}

#[cfg(test)]
mod tests;
