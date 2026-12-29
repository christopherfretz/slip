//! One side of a command, compiled to assembly text
//! (`spec/landed/migrate/WP-713.md` §5 and §6).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use slip_exec::process::{self, Child, Exit, GroupSampler, Io, Killed, Limits, SAMPLE_INTERVAL};
use slip_model::hash::{Hasher, content_digest};
use slip_model::wire::{Decoder, Encoder};
use slip_model::{Command, Digest};
use slip_spelling::real_path;

use super::tree::{Line, Tree};

/// Part of every key, to be raised when a flag or the entry changes.
const FORMAT: &[u8] = b"slip.emitted.v1";

/// Whose compiler a program is, by what it says of itself or by its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Family {
    Gcc,
    Clang,
}

impl Family {
    /// From the whole answer to `--version`.
    fn of_answer(said: &str) -> Option<Self> {
        if said.lines().next().is_some_and(|line| line.contains("clang version")) {
            return Some(Self::Clang);
        }
        // The two sentences of every driver of GCC, whatever its language and
        // the name it was started by.
        let gcc = ["Free Software Foundation", "see the source for copying conditions"];
        gcc.iter().all(|sentence| said.contains(sentence)).then_some(Self::Gcc)
    }
}

/// The family and the major version that the name of a program says, as in
/// `x86_64-linux-gnu-g++-13`.
pub(crate) fn said_by_name(name: &[u8]) -> (Option<Family>, Option<&str>) {
    let name = name.rsplit(|b| *b == b'/').next().unwrap_or_default();
    let name = std::str::from_utf8(name).unwrap_or_default();
    let version = name.rsplit_once('-').filter(|(_, version)| {
        version.starts_with(|c: char| c.is_ascii_digit())
            && version.chars().all(|c| c.is_ascii_digit() || c == '.')
    });
    let (name, version) = version.map_or((name, None), |(name, version)| (name, Some(version)));
    let is =
        |tool: &&str| name.strip_suffix(*tool).is_some_and(|p| p.is_empty() || p.ends_with('-'));
    let family = if ["clang", "clang++"].iter().any(&is) {
        Some(Family::Clang)
    } else if ["gcc", "g++", "gfortran"].iter().any(is) {
        Some(Family::Gcc)
    } else {
        None
    };
    (family, version.and_then(|v| v.split('.').next()).filter(|_| family.is_some()))
}

/// A program a command names, as this machine has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Compiler {
    pub program: PathBuf,
    /// `None` for one that is neither GCC nor clang.
    pub family: Option<Family>,
    /// The first line of `--version`.
    pub version: String,
    pub content: Digest,
}

/// The file the program `name` of a command in `directory` is.
pub(crate) fn find_program(name: &OsStr, directory: &Path) -> Option<PathBuf> {
    if name.as_bytes().contains(&b'/') {
        return Some(directory.join(name)).filter(|p| p.is_file());
    }
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).map(|dir| dir.join(name)).find(|p| p.is_file())
}

impl Compiler {
    pub fn ask(program: PathBuf) -> Result<Self, String> {
        let shown = program.display().to_string();
        let content = fs::read(&program).map_err(|e| format!("{shown}: {e}"))?;
        let mut process = process::command(&program);
        process.arg("--version");
        environment(&mut process, &[]);
        let limits = Limits { timeout: Some(Duration::from_mins(1)), ..Limits::default() };
        let io = Io { stdin: Stdio::null(), stdout: Stdio::piped(), stderr: Stdio::null() };
        let mut child = Child::spawn_command(&mut process, io, &limits)
            .map_err(|e| format!("cannot run {shown}: {e}"))?;
        let mut stdout = child.take_stdout();
        let mut text = Vec::new();
        if let Some(out) = &mut stdout {
            // Bounded: a program that is no compiler may write without end.
            let _ = io::Read::read_to_end(&mut io::Read::take(out, 64 * 1024), &mut text);
        }
        drop(stdout);
        let exit = child
            .wait_supervised(&GroupSampler, SAMPLE_INTERVAL)
            .map_err(|e| format!("cannot run {shown}: {e}"))?;
        let text = String::from_utf8_lossy(&text);
        let line = text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default();
        if !exit.status.success() || line.is_empty() {
            return Err(format!("{shown} does not answer `--version`"));
        }
        let (family, content) = (Family::of_answer(text.trim_start()), content_digest(&content));
        Ok(Self { program, family, version: line.to_owned(), content })
    }

    /// The major version: the first number of the version line that a dot
    /// follows.
    pub fn major(&self) -> Option<&str> {
        self.version.split(|c: char| !(c.is_ascii_digit() || c == '.')).find_map(|word| {
            let (major, rest) = word.split_once('.')?;
            (!major.is_empty() && rest.starts_with(|c: char| c.is_ascii_digit())).then_some(major)
        })
    }
}

/// Gives `process` the environment of a command and nothing else of ours.
fn environment(process: &mut std::process::Command, own: &[slip_model::EnvVar]) {
    process.env_clear();
    process.env("SOURCE_DATE_EPOCH", "0");
    for var in own {
        process.env(OsStr::from_bytes(&var.name), OsStr::from_bytes(&var.value));
    }
    if let Some(path) = std::env::var_os("PATH") {
        process.env("PATH", path);
    }
    process.env("LC_ALL", "C");
    // A cache in front of the compiler has entries of other runs.
    process.env("CCACHE_DISABLE", "1");
}

/// What one compile gave.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Side {
    pub text: String,
    /// The files the compiler read, by their paths in the source, with the
    /// digests of what it read.
    pub read: BTreeMap<PathBuf, Digest>,
    /// The largest resident size seen, in bytes; 0 for one of the cache.
    pub peak: u64,
}

/// Why a compile gave no side.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct NoSide {
    pub why: String,
    /// The first error line of a compiler that rejects its input.
    pub rejected: Option<String>,
    /// The compiler gave no text for a side, or no list of files.
    pub failed: bool,
}

impl NoSide {
    pub fn of_compiler(why: String) -> Self {
        Self { why, rejected: None, failed: true }
    }
}

impl From<String> for NoSide {
    fn from(why: String) -> Self {
        Self { why, rejected: None, failed: false }
    }
}

impl From<&str> for NoSide {
    fn from(why: &str) -> Self {
        why.to_owned().into()
    }
}

impl From<NoSide> for String {
    fn from(no: NoSide) -> Self {
        no.why
    }
}

/// The image a command is compiled on.
#[derive(Clone, Copy, Debug)]
pub(crate) struct OfImage<'a> {
    pub tree: &'a Tree,
    /// The files it changes, with their digests in it.
    pub changed: &'a BTreeMap<PathBuf, Digest>,
    /// The files the front end read for the command, which decide what of the
    /// image is part of the key.
    pub inputs: &'a BTreeSet<PathBuf>,
}

/// Compiles the sides of commands and keeps what they emit for the run.
#[derive(Debug)]
pub(crate) struct Builder {
    dir: PathBuf,
    limits: Limits,
    next: AtomicU64,
    digests: Mutex<HashMap<PathBuf, (SystemTime, u64, Digest)>>,
    /// Images kept, the oldest first, with their sizes.
    images: Mutex<Vec<(PathBuf, u64)>>,
}

/// How many bytes of texts of images are kept.
const KEPT_IMAGES: u64 = 4 << 30;

impl Builder {
    /// `dir` is the run's own and exists.
    pub fn new(dir: PathBuf, limits: Limits) -> Self {
        Self {
            dir,
            limits,
            next: AtomicU64::new(0),
            digests: Mutex::default(),
            images: Mutex::default(),
        }
    }

    /// The digest of a file of the source, read again when its time or size
    /// changed.
    fn digest(&self, path: &Path) -> Option<Digest> {
        let meta = fs::metadata(path).ok()?;
        let stamp = (meta.modified().ok()?, meta.len());
        let known = |d: &HashMap<_, _>| d.get(path).copied();
        if let Some((time, size, digest)) =
            known(&self.digests.lock().unwrap_or_else(PoisonError::into_inner))
            && (time, size) == stamp
        {
            return Some(digest);
        }
        let digest = content_digest(&fs::read(path).ok()?);
        let mut digests = self.digests.lock().unwrap_or_else(PoisonError::into_inner);
        digests.insert(path.to_owned(), (stamp.0, stamp.1, digest));
        Some(digest)
    }

    /// The text of `command` on the source, or on the image `tree` with the
    /// contents `changed`. An error is the reason why there is none.
    pub fn side(
        &self,
        command: &Command,
        compiler: &Compiler,
        image: Option<&OfImage<'_>>,
    ) -> Result<Side, NoSide> {
        let now = |path: &Path| match image.and_then(|i| i.changed.get(path)) {
            Some(digest) => Some(*digest),
            None => self.digest(path),
        };
        let line = Line::of(command);
        let key = key(command, &line, compiler, image);
        let entry = self.dir.join(key.to_string());
        if let Some(side) = read_entry(&entry, &key)
            && side.read.iter().all(|(path, digest)| now(path) == Some(*digest))
        {
            return Ok(side);
        }
        let line = image.map_or(line.clone(), |i| i.tree.line(&line));
        let mut side = self.compile(line, command, compiler).map_err(|no| match image {
            // The tree has another name in each run, and is gone after it.
            Some(image) => NoSide {
                why: image.tree.of_source(&no.why),
                rejected: no.rejected.map(|said| image.tree.of_source(&said)),
                failed: no.failed,
            },
            None => no,
        })?;
        let mut digests = BTreeMap::new();
        for path in std::mem::take(&mut side.read).into_keys() {
            // canonicalize: a file of Slip's own tree is known by it; `real_path` spells any other
            let opened = fs::canonicalize(&path).ok();
            let in_tree = image.as_ref().zip(opened);
            let of_image = in_tree.and_then(|(i, opened)| i.tree.source_path(&opened));
            let real = match of_image.clone() {
                Some(path) => path,
                None => real_path(&path)
                    .map_err(|e| format!("{} cannot be read again: {e}", path.display()))?,
            };
            if of_image.is_none() && image.as_ref().is_some_and(|i| i.changed.contains_key(&real)) {
                let real = real.display();
                return Err(format!("the compiler read {real} of the source for the image").into());
            }
            let digest =
                now(&real).ok_or_else(|| format!("{} cannot be read again", real.display()))?;
            digests.insert(real, digest);
        }
        side.read = digests;
        self.keep(&entry, &key, &side, image.is_some());
        Ok(side)
    }

    /// The files the compiler reads for `command` on the source. It is asked
    /// for the list alone, which takes no compile.
    pub fn reads(
        &self,
        command: &Command,
        compiler: &Compiler,
    ) -> Result<BTreeSet<PathBuf>, String> {
        let mut line = Line::of(command);
        let files = self.files();
        let [_, depends, errors] = &files.0;
        line.add([b"-M".to_vec(), b"-MF".to_vec(), words(depends)]);
        self.run(&line, command, compiler, errors, None)?;
        listed(depends, &line)?.map(|path| real(&path)).collect()
    }

    /// The files the compiler reads for a command that the front end does not
    /// take, in any language, and how many processes it took to know. It
    /// writes nothing into the directory of the command. An error is why the
    /// compiler does not say it. An empty list is no answer: clang gives one
    /// for a file that it hands on to another compiler.
    pub fn asked(
        &self,
        command: &Command,
        compiler: &Compiler,
    ) -> (u64, Result<BTreeSet<PathBuf>, String>) {
        let mut runs = 0;
        let list = Own::new(self).and_then(|own| self.ask(command, compiler, &own, &mut runs));
        (runs, list)
    }

    fn ask(
        &self,
        command: &Command,
        compiler: &Compiler,
        own: &Own,
        runs: &mut u64,
    ) -> Result<BTreeSet<PathBuf>, String> {
        let Some(family) = compiler.family else {
            return Err(format!(
                "not asked: {} ({}) is neither a GCC nor a clang",
                compiler.program.display(),
                compiler.version
            ));
        };
        let line = Line::question(command);
        let (list, errors, output) = (own.at("list"), own.at("err"), own.at("out"));
        let mut run = |line: &Line, to: Option<&Path>| {
            *runs += 1;
            self.run(line, command, compiler, &errors, to)
        };
        // Several inputs have a rule each. In a file of `-MF` only the last
        // one stays.
        let with = |line: &Line, more: &[&[u8]]| {
            let mut line = line.clone();
            line.add(more.iter().map(|w| w.to_vec()));
            line
        };
        let (modules, assembled) = (words(&own.0), [b"-Wa,--MD,".to_vec(), words(&list)].concat());
        let (to_list, to_output) = (words(&list), words(&output));
        if family == Family::Clang {
            run(&with(&line, &[b"-w", b"-M", b"-MF", &to_list, b"-o", &to_output]), None)?;
            return answer(&list, &line);
        }
        let line = with(&line, &[b"-J", &modules]);
        match run(&with(&line, &[b"-w", b"-M"]), Some(&list)) {
            // The compiler reads another language than C and says what it
            // needs to list the files.
            Err(no) if no.why.contains("use '-cpp'") => {
                let mut plain = with(&line, &[b"-fsyntax-only"]);
                plain.leave_out(b"-w");
                run(&plain, None)?;
                let said = fs::read(&errors).unwrap_or_default();
                if String::from_utf8_lossy(&said).contains("Illegal preprocessor directive") {
                    return Err(
                        "its list would follow the lines with `#`, which the compile does \
                                not"
                        .to_owned(),
                    );
                }
                run(&with(&line, &[b"-w", b"-cpp", b"-M"]), Some(&list))?;
            }
            run => drop(run?),
        }
        if fs::metadata(&list).is_ok_and(|m| m.len() == 0) {
            // Nothing is preprocessed. The assembler has a list of its own.
            fs::remove_file(&list).map_err(|e| format!("{}: {e}", list.display()))?;
            run(&with(&line, &[b"-w", b"-c", b"-o", &to_output, &assembled]), None)?;
        }
        answer(&list, &line)
    }

    /// The precompiled header that the compiler takes for `command` on the
    /// image `tree`, if it says so.
    pub fn precompiled(
        &self,
        command: &Command,
        compiler: &Compiler,
        tree: &Tree,
    ) -> Option<String> {
        let mut line = tree.line(&Line::of(command));
        line.add([b"-fsyntax-only".to_vec(), b"-H".to_vec()]);
        let files = self.files();
        let [_, _, errors] = &files.0;
        self.run(&line, command, compiler, errors, None).ok()?;
        let said = fs::read(errors).ok()?;
        let said = String::from_utf8_lossy(&said);
        said.lines().find_map(|line| line.strip_prefix("! ")).map(str::to_owned)
    }

    /// Names for what one run of a compiler writes.
    fn files(&self) -> Files {
        let n = self.next.fetch_add(1, Ordering::Relaxed);
        Files(["s", "d", "err"].map(|ending| self.dir.join(format!("{n}.{ending}"))))
    }

    /// Runs `line`, the errors of which go to the file `errors`, and what it
    /// prints to `output`.
    fn run(
        &self,
        line: &Line,
        command: &Command,
        compiler: &Compiler,
        errors: &Path,
        output: Option<&Path>,
    ) -> Result<Exit, NoSide> {
        let mut process = process::command(&compiler.program);
        process.args(line.argv.iter().skip(1).map(|w| OsStr::from_bytes(w)));
        process.current_dir(&line.directory);
        environment(&mut process, &command.env);
        let failed = |e: io::Error| format!("cannot run {}: {e}", compiler.program.display());
        let stderr = fs::File::create(errors).map_err(failed)?;
        let stdout = output.map(fs::File::create).transpose().map_err(failed)?;
        let stdout = stdout.map_or_else(Stdio::null, Stdio::from);
        let io = Io { stdin: Stdio::null(), stdout, stderr: stderr.into() };
        let mut child = Child::spawn_command(&mut process, io, &self.limits).map_err(failed)?;
        let exit = child.wait_supervised(&GroupSampler, SAMPLE_INTERVAL).map_err(failed)?;
        match exit.killed {
            Some(Killed::Time) => return Err("the compiler ran out of time".into()),
            Some(Killed::Memory) => return Err("the compiler ran out of memory".into()),
            Some(Killed::Signal) => return Err("interrupted".into()),
            None => {}
        }
        if !exit.status.success() {
            let said = fs::read(errors).unwrap_or_default();
            let said = String::from_utf8_lossy(&said);
            let error = |l: &&str| l.contains("error") || l.contains("Error:");
            let first = said.lines().find(error).or_else(|| said.lines().next());
            let first = first.unwrap_or("no message");
            return Err(NoSide {
                why: format!("does not compile: {first}"),
                rejected: Some(first.to_owned()),
                failed: true,
            });
        }
        Ok(exit)
    }

    fn compile(
        &self,
        mut line: Line,
        command: &Command,
        compiler: &Compiler,
    ) -> Result<Side, NoSide> {
        let files = self.files();
        let [text, depends, errors] = &files.0;
        line.add([b"-MD".to_vec(), b"-MF".to_vec(), words(depends), b"-o".to_vec(), words(text)]);
        let exit = self.run(&line, command, compiler, errors, None)?;
        let asm = fs::read(text).map_err(|e| format!("the compiler wrote no text: {e}"))?;
        let read = listed(depends, &line)?.map(|path| (path, Digest([0; 32]))).collect();
        Ok(Side {
            text: String::from_utf8(asm).map_err(|_| "the text is not UTF-8".to_owned())?,
            read,
            peak: exit.peak.hwm.max(exit.peak.rss),
        })
    }

    /// Keeps `side`; what cannot be written is compiled again.
    fn keep(&self, entry: &Path, key: &Digest, side: &Side, image: bool) {
        let bytes = entry_bytes(key, side);
        let n = self.next.fetch_add(1, Ordering::Relaxed);
        let part = self.dir.join(format!("{n}.part"));
        if fs::write(&part, &bytes).and_then(|()| fs::rename(&part, entry)).is_err() {
            let _ = fs::remove_file(&part);
            return;
        }
        if !image {
            return;
        }
        let mut images = self.images.lock().unwrap_or_else(PoisonError::into_inner);
        images.retain(|(path, _)| path != entry);
        images.push((entry.to_owned(), bytes.len() as u64));
        let mut total: u64 = images.iter().map(|(_, size)| size).sum();
        while total > KEPT_IMAGES && images.len() > 1 {
            let (oldest, freed) = images.remove(0);
            let _ = fs::remove_file(oldest);
            total -= freed;
        }
    }
}

/// A directory of a [`Builder`] for what one question writes. It goes with
/// the value.
struct Own(PathBuf);

impl Own {
    fn new(builder: &Builder) -> Result<Self, String> {
        let n = builder.next.fetch_add(1, Ordering::Relaxed);
        let dir = builder.dir.join(format!("{n}.asked"));
        fs::create_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        Ok(Self(dir))
    }

    fn at(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Own {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn real(path: &Path) -> Result<PathBuf, String> {
    real_path(path).map_err(|e| format!("{} cannot be read again: {e}", path.display()))
}

/// The files of every rule at `list` that a compiler wrote for `line`. No
/// file at all is no answer.
fn answer(list: &Path, line: &Line) -> Result<BTreeSet<PathBuf>, String> {
    let list = fs::read(list).unwrap_or_default();
    let files = rules(&list).ok_or_else(|| "its answer is no list of files".to_owned())?;
    if files.is_empty() {
        return Err("it lists nothing that it reads".to_owned());
    }
    files.into_iter().map(|path| real(&line.directory.join(path))).collect()
}

/// The files of the rules of `list`, one after the other; `None` if a line
/// is no rule.
fn rules(list: &[u8]) -> Option<Vec<PathBuf>> {
    let mut files = Vec::new();
    let mut rest = list;
    while !rest.is_empty() {
        let goes_on = |at: usize| {
            let line = rest[..at].strip_suffix(b"\r").unwrap_or(&rest[..at]);
            line.ends_with(b"\\")
        };
        let end = (0..rest.len()).find(|&at| rest[at] == b'\n' && !goes_on(at));
        let (rule, after) = rest.split_at(end.map_or(rest.len(), |at| at + 1));
        rest = after;
        if rule.trim_ascii().is_empty() {
            continue;
        }
        if !rule.split(u8::is_ascii_whitespace).any(|word| word.ends_with(b":")) {
            return None;
        }
        files.extend(dependencies(rule));
    }
    Some(files)
}

fn words(path: &Path) -> Vec<u8> {
    path.as_os_str().as_bytes().to_vec()
}

/// The paths of the list at `depends` that a compiler wrote for `line`.
fn listed(depends: &Path, line: &Line) -> Result<impl Iterator<Item = PathBuf>, String> {
    let list =
        fs::read(depends).map_err(|e| format!("the compiler did not list what it read: {e}"))?;
    let directory = line.directory.clone();
    Ok(dependencies(&list).into_iter().map(move |path| directory.join(path)))
}

/// Files that go with the value.
struct Files([PathBuf; 3]);

impl Drop for Files {
    fn drop(&mut self) {
        for path in &self.0 {
            let _ = fs::remove_file(path);
        }
    }
}

/// What decides the text of a side, but for the files it reads: an entry
/// lists those.
fn key(command: &Command, line: &Line, compiler: &Compiler, image: Option<&OfImage<'_>>) -> Digest {
    let mut e = Encoder::new();
    e.bytes(FORMAT).bytes(compiler.program.as_os_str().as_bytes()).digest(&compiler.content);
    e.str(&compiler.version).bytes(line.directory.as_os_str().as_bytes());
    e.count(line.argv.len());
    line.argv.iter().for_each(|w| {
        e.bytes(w);
    });
    e.count(command.env.len());
    for var in &command.env {
        e.bytes(&var.name).bytes(&var.value);
    }
    let changed: Vec<(&PathBuf, &Digest)> = image.map_or_else(Vec::new, |i| {
        i.changed.iter().filter(|(path, _)| i.inputs.contains(*path)).collect()
    });
    e.bool(image.is_some()).count(changed.len());
    for (path, digest) in changed {
        e.bytes(path.as_os_str().as_bytes()).digest(digest);
    }
    content_digest(e.as_bytes())
}

fn sum(key: &Digest, bytes: &[u8]) -> Digest {
    Hasher::new().update(key.as_bytes()).update(bytes).finalize()
}

fn entry_bytes(key: &Digest, side: &Side) -> Vec<u8> {
    let mut e = Encoder::new();
    e.str(&side.text).count(side.read.len());
    for (path, digest) in &side.read {
        e.bytes(path.as_os_str().as_bytes()).digest(digest);
    }
    let sum = sum(key, e.as_bytes());
    let mut bytes = e.into_bytes();
    bytes.extend_from_slice(sum.as_bytes());
    bytes
}

/// A whole entry of `key`; any other is none.
fn read_entry(path: &Path, key: &Digest) -> Option<Side> {
    let bytes = fs::read(path).ok()?;
    let (body, end) = bytes.split_at(bytes.len().checked_sub(32)?);
    if sum(key, body).as_bytes() != end {
        return None;
    }
    let mut d = Decoder::new(body);
    let text = d.str().ok()?.to_owned();
    let mut read = BTreeMap::new();
    for _ in 0..d.count().ok()? {
        let path = PathBuf::from(OsString::from_vec(d.bytes().ok()?.to_vec()));
        read.insert(path, d.digest().ok()?);
    }
    Some(Side { text, read, peak: 0 })
}

/// The files of a rule a compiler wrote for `make`.
fn dependencies(rule: &[u8]) -> Vec<PathBuf> {
    let mut words: Vec<Vec<u8>> = Vec::new();
    let mut word: Vec<u8> = Vec::new();
    let mut at = 0;
    while let Some(&b) = rule.get(at) {
        let next = rule.get(at + 1).copied();
        at += 1;
        match (b, next) {
            (b'\\', Some(b'\n')) => at += 1,
            (b'\\', Some(b'\r')) if rule.get(at + 1) == Some(&b'\n') => at += 2,
            (b'\\', Some(c @ (b' ' | b'#' | b'\\' | b':'))) => {
                word.push(c);
                at += 1;
                continue;
            }
            (b'$', Some(b'$')) => {
                word.push(b'$');
                at += 1;
                continue;
            }
            (b' ' | b'\t' | b'\n' | b'\r', _) => {}
            _ => {
                word.push(b);
                continue;
            }
        }
        if !word.is_empty() {
            words.push(std::mem::take(&mut word));
        }
    }
    words.push(word);
    let target = words.iter().position(|w| w.ends_with(b":")).map_or(0, |n| n + 1);
    let files = words.into_iter().skip(target).filter(|w| !w.is_empty());
    files.map(|w| PathBuf::from(OsString::from_vec(w))).collect()
}

/// The directory of the C++ library a compile read
/// (`<prefix>/include/c++/<version>`), by its real path; an error if it read
/// two.
pub(crate) fn library(read: &BTreeMap<PathBuf, Digest>) -> Result<Option<PathBuf>, String> {
    let mut found: Option<PathBuf> = None;
    for path in read.keys() {
        let Some(dir) = path.ancestors().skip(1).find(|dir| {
            let parent = dir.parent();
            parent.is_some_and(|p| p.ends_with("include/c++"))
        }) else {
            continue;
        };
        match &found {
            Some(other) if other != dir => {
                return Err(format!("{} and {}", other.display(), dir.display()));
            }
            Some(_) => {}
            None => found = Some(dir.to_owned()),
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests;
