//! Programs built by the Clang oracle and by each GCC of the host.
//!
//! [`Build`] is a Clang command that builds an image (the sources of a test
//! before or after a move). Running it also runs the same build with each of
//! [`GCCS`], at `-O2` and without `-fPIC`, and compares the verdicts.
//! [`Program`] is what Clang linked; running it also runs what each GCC
//! linked, and compares the exit status and the output. GCC tells some wrong
//! images from right ones that Clang does not, and only when it optimizes.
//!
//! A difference fails the test. Two guards say otherwise, each for the rest
//! of the test: [`differs`], where the compilers disagree on the sources as
//! well, and [`clang_only`], for a program written for Clang.

#![allow(dead_code, reason = "test binaries do not all build images")]

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{OsStr, OsString};
use std::io::{Result, Write as _};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Output, Stdio};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

use super::{Subject, find_subject, isolated_command};

/// The compilers beside Clang. The gate requires the second one.
pub const GCCS: [&str; 2] = ["g++-13", REQUIRED];
const REQUIRED: &str = "g++-14";

/// What a GCC did otherwise than Clang, in building or running one image.
pub type Difference = (&'static str, String);
const RAN: &str = "builds another program";

/// The differences of each output Clang was asked for in this process.
static BUILT: Mutex<BTreeMap<PathBuf, Vec<Difference>>> = Mutex::new(BTreeMap::new());

fn built() -> MutexGuard<'static, BTreeMap<PathBuf, Vec<Difference>>> {
    BUILT.lock().unwrap_or_else(PoisonError::into_inner)
}

fn installed(name: &str) -> Option<&'static Subject> {
    static FOUND: OnceLock<[Option<Subject>; 2]> = OnceLock::new();
    let found = FOUND.get_or_init(|| {
        let found = GCCS.map(|name| find_subject(&[name]));
        for (name, _) in GCCS.iter().zip(&found).filter(|(_, found)| found.is_none()) {
            // Past the test's own output, which is shown only for a failure.
            let _ = writeln!(std::io::stderr(), "note: no {name} on PATH: Clang judges alone");
        }
        found
    });
    found[GCCS.iter().position(|gcc| *gcc == name).expect("one of GCCS")].as_ref()
}

struct Guard {
    id: usize,
    gccs: &'static [&'static str],
    text: &'static str,
    seen: BTreeSet<&'static str>,
}

thread_local! {
    static GUARDS: RefCell<(usize, Vec<Guard>)> = const { RefCell::new((0, Vec::new())) };
    static CLANG_ONLY: Cell<Option<&'static str>> = const { Cell::new(None) };
}

/// See [`differs`].
#[must_use = "the difference is known while this lives"]
pub struct Differs(usize);

/// Each of `gccs` builds or runs an image of this test otherwise than Clang,
/// and says `text` about it. Only for a program on whose sources the
/// compilers disagree too. Fails the test when a GCC of them no longer does.
pub fn differs(gccs: &'static [&'static str], text: &'static str) -> Differs {
    GUARDS.with_borrow_mut(|(next, guards)| {
        *next += 1;
        guards.push(Guard { id: *next, gccs, text, seen: BTreeSet::new() });
        Differs(*next)
    })
}

impl Drop for Differs {
    fn drop(&mut self) {
        let guard = GUARDS.with_borrow_mut(|(_, guards)| {
            let at = guards.iter().position(|guard| guard.id == self.0).expect("this guard");
            guards.remove(at)
        });
        if std::thread::panicking() {
            return;
        }
        for gcc in guard.gccs.iter().filter(|gcc| installed(gcc).is_some()) {
            assert!(guard.seen.contains(gcc), "{gcc} no longer differs: {}", guard.text);
        }
    }
}

/// See [`clang_only`].
#[must_use = "Clang judges alone while this lives"]
pub struct ClangOnly(());

/// Clang judges the images of this test alone, for `reason`. Each is counted
/// as skipped.
pub fn clang_only(reason: &'static str) -> ClangOnly {
    let outer = CLANG_ONLY.replace(Some(reason));
    assert!(outer.is_none(), "one reason for each test");
    ClangOnly(())
}

impl Drop for ClangOnly {
    fn drop(&mut self) {
        CLANG_ONLY.set(None);
    }
}

fn settle((gcc, what): &Difference) {
    if CLANG_ONLY.get().is_some() {
        return;
    }
    let known = GUARDS.with_borrow_mut(|(_, guards)| {
        let guard = guards.iter_mut().find(|g| g.gccs.contains(gcc) && what.contains(g.text));
        guard.map(|guard| guard.seen.insert(gcc))
    });
    assert!(known.is_some(), "{gcc} {what}");
}

/// The images built below `dir` are judged again, by a test that did not
/// build them itself.
pub fn reused(dir: &Path) {
    let differences: Vec<_> = built()
        .iter()
        .filter(|(path, _)| path.starts_with(dir))
        .flat_map(|(_, differences)| differences.clone())
        .collect();
    differences.iter().for_each(settle);
}

/// What the GCCs' programs beside `exe` did otherwise than Clang's.
pub fn differences_of_runs(exe: &Path) -> Vec<Difference> {
    let all = built().get(exe).cloned().unwrap_or_default();
    all.into_iter().filter(|(_, what)| what.starts_with(RAN)).collect()
}

/// Whether to run `gcc` for one image; a skip is one printed line.
fn runs(gcc: &str) -> Option<&'static Subject> {
    if let Some(reason) = CLANG_ONLY.get() {
        // libtest names a test's thread after the test.
        let test = std::thread::current().name().unwrap_or("a thread").to_owned();
        println!("{test}: skipped: {gcc}: Clang alone: {reason}");
        return None;
    }
    let found = installed(gcc);
    if found.is_none() {
        let required = std::env::var_os("SLIP_REQUIRE_ALL").is_some_and(|v| v == "1");
        assert!(!(required && gcc == REQUIRED), "no {gcc} on PATH (SLIP_REQUIRE_ALL=1)");
        println!("skipped: {gcc}: not on PATH");
    }
    found
}

/// The file `gcc` makes where Clang makes `out`.
fn sibling(out: &Path, gcc: &str) -> PathBuf {
    let mut name = out.as_os_str().to_owned();
    name.push(".");
    name.push(gcc);
    PathBuf::from(name)
}

/// A build of an image: a Clang command, repeated with each GCC.
pub struct Build(Command);

impl Build {
    pub(super) fn new(clang: Command) -> Build {
        Build(clang)
    }

    /// The Clang command alone, for a test of the oracle itself.
    pub fn into_clang(self) -> Command {
        self.0
    }

    pub fn arg(&mut self, arg: impl AsRef<OsStr>) -> &mut Build {
        self.0.arg(arg);
        self
    }

    pub fn args(&mut self, args: impl IntoIterator<Item = impl AsRef<OsStr>>) -> &mut Build {
        self.0.args(args);
        self
    }

    pub fn env(&mut self, key: impl AsRef<OsStr>, value: impl AsRef<OsStr>) -> &mut Build {
        self.0.env(key, value);
        self
    }

    pub fn current_dir(&mut self, dir: impl AsRef<Path>) -> &mut Build {
        self.0.current_dir(dir);
        self
    }

    /// Clang's verdict, once every GCC gave the same.
    pub fn output(&mut self) -> Result<Output> {
        let clang = self.0.output()?;
        let request = Request::of(&self.0);
        let mut differences = Vec::new();
        for gcc in GCCS {
            if let Some(out) = &request.out {
                let _ = std::fs::remove_file(sibling(out, gcc));
            }
            let Some(subject) = runs(gcc) else {
                // Another test that gets this image does not take it as judged.
                differences.push((gcc, "was not asked about a reused image".to_owned()));
                continue;
            };
            let Some(mut command) = request.command(gcc, subject) else { continue };
            for (key, value) in self.0.get_envs() {
                command.env(key, value.expect("the oracle's environment is cleared"));
            }
            let output = command.output()?;
            if output.status.success() == clang.status.success() {
                continue;
            }
            if let Some(out) = &request.out {
                let _ = std::fs::remove_file(sibling(out, gcc));
            }
            let (did, said) = if clang.status.success() {
                ("rejects what Clang accepts", &output.stderr)
            } else {
                ("accepts what Clang rejects", &clang.stderr)
            };
            let what = format!("{did}: {command:?}\n{}", String::from_utf8_lossy(said));
            differences.push((gcc, what));
            settle(differences.last().unwrap());
        }
        if let Some(out) = request.out {
            built().insert(out, differences);
        }
        Ok(clang)
    }

    pub fn status(&mut self) -> Result<ExitStatus> {
        Ok(self.output()?.status)
    }
}

/// The parts of a Clang command that a GCC command is made of.
struct Request {
    dir: PathBuf,
    words: Vec<OsString>,
    /// What `-o` names. A check of the syntax has none.
    out: Option<PathBuf>,
    overlay: Option<PathBuf>,
}

impl Request {
    fn of(clang: &Command) -> Request {
        let dir = std::path::absolute(clang.get_current_dir().unwrap_or(Path::new("."))).unwrap();
        let (mut words, mut out, mut overlay) = (Vec::new(), None, None);
        let mut args = clang.get_args();
        while let Some(arg) = args.next() {
            let mut file = || Some(dir.join(args.next().expect("the option's file")));
            match arg.to_str() {
                Some("-o") => out = file(),
                Some("-ivfsoverlay") => overlay = file(),
                _ => words.push(arg.to_owned()),
            }
        }
        assert!(
            out.is_some() || words.iter().any(|word| word == "-fsyntax-only"),
            "an image needs `-o`: {clang:?}"
        );
        Request { dir, words, out, overlay }
    }

    /// The command for `gcc`. `None` when it rejected one of the objects.
    fn command(&self, gcc: &str, subject: &Subject) -> Option<Command> {
        let mut command = subject.command();
        // The driver looks for the assembler and the linker on PATH.
        command.env("PATH", std::env::var_os("PATH").expect("PATH")).env("LC_ALL", "C");
        command.arg("-O2").current_dir(&self.dir);
        let tree = self.overlay.as_deref().map(|overlay| Tree::new(overlay, self));
        for word in &self.words {
            let object = self.dir.join(word);
            if built().contains_key(&object) {
                let object = sibling(&object, gcc);
                if !object.is_file() {
                    return None;
                }
                command.arg(object);
                continue;
            }
            match word.to_str().unwrap_or_default() {
                "--no-default-config" | "-fno-crash-diagnostics" | "-fuse-ld=lld" | "-fPIC"
                // GCC has no such warning.
                | "-Werror=inline-namespace-reopened-noninline" => {}
                "-Wno-everything" => {
                    command.arg("-w");
                }
                // The objects are not position independent. Linking them to one
                // object finds what a shared object finds here: a name defined
                // twice.
                "-shared" => {
                    command.arg("-r");
                }
                // GCC 13 knows the last C standard by its draft's name.
                "-std=c23" => {
                    command.arg("-std=c2x");
                }
                flag if flag.starts_with("-O") || flag.starts_with("-fclang-abi-compat=") => {}
                _ => {
                    command.arg(tree.as_ref().map_or_else(|| word.clone(), |t| t.moved(word)));
                }
            }
        }
        if let Some(out) = &self.out {
            command.arg("-o").arg(sibling(out, gcc));
        }
        Some(command)
    }
}

/// An overlay as a real tree, because GCC reads none: the overlay's own
/// directory and those the command names, with links to their files, and the
/// overlay's files.
struct Tree {
    /// The directories, each at its own path below `root`.
    dirs: Vec<PathBuf>,
    root: PathBuf,
    cwd: PathBuf,
}

const TREE: &str = "tree-of-overlay";

impl Tree {
    fn new(overlay: &Path, request: &Request) -> Tree {
        let files = overlay_files(&std::fs::read_to_string(overlay).unwrap());
        let mut dirs: Vec<_> =
            files.iter().map(|(at, _)| at.parent().unwrap().to_owned()).collect();
        dirs.push(overlay.parent().unwrap().to_owned());
        for path in request.words.iter().filter_map(|word| named(word)).map(|(_, path)| path) {
            let path = request.dir.join(path);
            if path.is_dir() && !path.starts_with("/usr") {
                dirs.push(path);
            } else if path.is_file() {
                dirs.push(path.parent().unwrap().to_owned());
            }
        }
        dirs.sort();
        dirs.dedup_by(|inner, outer| inner.starts_with(outer));
        let root = overlay.with_extension(TREE);
        if root.exists() {
            std::fs::remove_dir_all(&root).unwrap();
        }
        let tree = Tree { dirs, root, cwd: request.dir.clone() };
        for dir in &tree.dirs {
            link_files(dir, &tree.at(dir));
        }
        for (at, contents) in files {
            let at = tree.at(&at);
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            let _ = std::fs::remove_file(&at);
            std::os::unix::fs::symlink(overlay.parent().unwrap().join(contents), at).unwrap();
        }
        tree
    }

    fn at(&self, path: &Path) -> PathBuf {
        self.root.join(path.strip_prefix("/").expect("an absolute path"))
    }

    /// `word` with the path it names, or its include directory, in this tree.
    fn moved(&self, word: &OsStr) -> OsString {
        let Some((option, path)) = named(word) else { return word.to_owned() };
        let path = self.cwd.join(path);
        // Any other word: an option, say.
        if !path.exists() || !self.dirs.iter().any(|dir| path.starts_with(dir)) {
            return word.to_owned();
        }
        let mut moved = OsString::from(option);
        moved.push(self.at(&path));
        moved
    }
}

/// The option and the directory of `-I<dir>`; any other word may be a path.
/// `None` for `-I` alone: its directory is the next word.
fn named(word: &OsStr) -> Option<(&'static str, &Path)> {
    let (option, path) =
        word.as_bytes().strip_prefix(b"-I").map_or(("", word.as_bytes()), |dir| ("-I", dir));
    (!path.is_empty()).then(|| (option, Path::new(OsStr::from_bytes(path))))
}

fn link_files(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let to = to.join(path.file_name().unwrap());
        if !path.is_dir() {
            std::os::unix::fs::symlink(&path, to).unwrap();
        } else if path.extension() != Some(OsStr::new(TREE)) {
            link_files(&path, &to);
        }
    }
}

/// The files of an overlay in the form `slip migrate run --vfs` writes, and
/// the file with the contents of each.
fn overlay_files(text: &str) -> Vec<(PathBuf, PathBuf)> {
    let mut strings = Vec::new();
    let mut chars = text.chars();
    while chars.by_ref().any(|c| c == '"') {
        let mut string = String::new();
        loop {
            match chars.next().expect("the end of the string") {
                '"' => break,
                '\\' => match chars.next() {
                    Some(c @ ('"' | '\\' | '/')) => string.push(c),
                    c => panic!("an escape this reader does not know: {c:?}"),
                },
                c => string.push(c),
            }
        }
        strings.push(string);
    }
    let (mut dir, mut name, mut files) = (PathBuf::new(), String::new(), Vec::new());
    let mut strings = strings.into_iter();
    while let Some(key) = strings.next() {
        match key.as_str() {
            "name" => name = strings.next().unwrap(),
            "type" if strings.next().unwrap() == "directory" => dir = PathBuf::from(&name),
            "external-contents" => {
                files.push((dir.join(&name), PathBuf::from(strings.next().unwrap())));
            }
            _ => {}
        }
    }
    files
}

/// A program Clang linked, and those the GCCs linked from the same image.
pub struct Program {
    exe: PathBuf,
    clang: Command,
}

impl Program {
    pub(in super::super) fn new(exe: PathBuf, clang: Command) -> Program {
        Program { exe, clang }
    }

    /// The program Clang linked alone, for a test of the oracle itself.
    pub fn into_clang(self) -> Command {
        self.clang
    }

    /// What Clang's program did, once every GCC's program did the same.
    pub fn output(&mut self) -> Result<Output> {
        assert!(built().contains_key(&self.exe), "not built as an image: {}", self.exe.display());
        let clang = self.clang.stdin(Stdio::null()).output()?;
        for gcc in GCCS {
            let exe = sibling(&self.exe, gcc);
            // Absent where the build differs or is Clang's alone.
            if !exe.is_file() {
                continue;
            }
            let output = isolated_command(&exe)
                .envs(self.clang.get_envs().filter_map(|(key, value)| Some((key, value?))))
                .stdin(Stdio::null())
                .output()?;
            if (output.status, &output.stdout) == (clang.status, &clang.stdout) {
                continue;
            }
            let difference = (
                gcc,
                format!(
                    "{RAN}: {}, {:?}; Clang's: {}, {:?} ({})",
                    output.status,
                    String::from_utf8_lossy(&output.stdout),
                    clang.status,
                    String::from_utf8_lossy(&clang.stdout),
                    self.exe.display()
                ),
            );
            settle(&difference);
            let mut built = built();
            let known = built.get_mut(&self.exe).expect("built above");
            if !known.contains(&difference) {
                known.push(difference);
            }
        }
        Ok(clang)
    }

    pub fn status(&mut self) -> Result<ExitStatus> {
        Ok(self.output()?.status)
    }
}
