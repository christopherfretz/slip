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

/// A program a command names, as this machine has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Compiler {
    pub program: PathBuf,
    /// The first line of `--version`.
    pub version: String,
    pub content: Digest,
}

/// The file the program `name` of a command in `directory` is.
pub(super) fn find_program(name: &OsStr, directory: &Path) -> Option<PathBuf> {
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
        Ok(Self { program, version: line.to_owned(), content: content_digest(&content) })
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
pub(super) struct Side {
    pub text: String,
    /// The files the compiler read, by their paths in the source, with the
    /// digests of what it read.
    pub read: BTreeMap<PathBuf, Digest>,
    pub seconds: f64,
    /// The processor time in seconds, if it was compiled with `-time`.
    pub cpu: f64,
    /// The largest resident size seen, in bytes; 0 for one of the cache.
    pub peak: u64,
}

/// The image a command is compiled on.
#[derive(Clone, Copy, Debug)]
pub(super) struct OfImage<'a> {
    pub tree: &'a Tree,
    /// The files it changes, with their digests in it.
    pub changed: &'a BTreeMap<PathBuf, Digest>,
    /// The files the front end read for the command, which decide what of the
    /// image is part of the key.
    pub inputs: &'a BTreeSet<PathBuf>,
}

/// Compiles the sides of commands and keeps what they emit for the run.
#[derive(Debug)]
pub(super) struct Builder {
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
    /// contents `changed`, compiled with `flags` too. An error is the reason
    /// why there is none.
    pub fn side(
        &self,
        command: &Command,
        compiler: &Compiler,
        image: Option<&OfImage<'_>>,
        flags: &[&str],
    ) -> Result<Side, String> {
        let now = |path: &Path| match image.and_then(|i| i.changed.get(path)) {
            Some(digest) => Some(*digest),
            None => self.digest(path),
        };
        let mut line = Line::of(command);
        line.add(flags.iter().map(|flag| flag.as_bytes().to_vec()));
        let key = key(command, &line, compiler, image);
        let entry = self.dir.join(key.to_string());
        if let Some(side) = read_entry(&entry, &key)
            && side.read.iter().all(|(path, digest)| now(path) == Some(*digest))
        {
            return Ok(side);
        }
        let line = image.map_or(line.clone(), |i| i.tree.line(&line));
        let mut side = self.compile(line, command, compiler)?;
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
                return Err(format!(
                    "the compiler read {} of the source for the image",
                    real.display()
                ));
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
        self.run(&line, command, compiler, errors)?;
        let of = |path: PathBuf| {
            real_path(&path).map_err(|e| format!("{} cannot be read again: {e}", path.display()))
        };
        listed(depends, &line)?.map(of).collect()
    }

    /// Names for what one run of a compiler writes.
    fn files(&self) -> Files {
        let n = self.next.fetch_add(1, Ordering::Relaxed);
        Files(["s", "d", "err"].map(|ending| self.dir.join(format!("{n}.{ending}"))))
    }

    /// Runs `line`, the errors of which go to the file `errors`.
    fn run(
        &self,
        line: &Line,
        command: &Command,
        compiler: &Compiler,
        errors: &Path,
    ) -> Result<Exit, String> {
        let mut process = process::command(&compiler.program);
        process.args(line.argv.iter().skip(1).map(|w| OsStr::from_bytes(w)));
        process.current_dir(&line.directory);
        environment(&mut process, &command.env);
        let failed = |e: io::Error| format!("cannot run {}: {e}", compiler.program.display());
        let stderr = fs::File::create(errors).map_err(failed)?;
        let io = Io { stdin: Stdio::null(), stdout: Stdio::null(), stderr: stderr.into() };
        let mut child = Child::spawn_command(&mut process, io, &self.limits).map_err(failed)?;
        let exit = child.wait_supervised(&GroupSampler, SAMPLE_INTERVAL).map_err(failed)?;
        match exit.killed {
            Some(Killed::Time) => return Err("the compiler ran out of time".to_owned()),
            Some(Killed::Memory) => return Err("the compiler ran out of memory".to_owned()),
            Some(Killed::Signal) => return Err("interrupted".to_owned()),
            None => {}
        }
        if !exit.status.success() {
            let said = fs::read(errors).unwrap_or_default();
            let said = String::from_utf8_lossy(&said);
            let first = said.lines().find(|l| l.contains("error")).or_else(|| said.lines().next());
            return Err(format!("does not compile: {}", first.unwrap_or("no message")));
        }
        Ok(exit)
    }

    fn compile(
        &self,
        mut line: Line,
        command: &Command,
        compiler: &Compiler,
    ) -> Result<Side, String> {
        let files = self.files();
        let [text, depends, errors] = &files.0;
        line.add([b"-MD".to_vec(), b"-MF".to_vec(), words(depends), b"-o".to_vec(), words(text)]);
        let exit = self.run(&line, command, compiler, errors)?;
        let asm = fs::read(text).map_err(|e| format!("the compiler wrote no text: {e}"))?;
        let read = listed(depends, &line)?.map(|path| (path, Digest([0; 32]))).collect();
        Ok(Side {
            text: String::from_utf8(asm).map_err(|_| "the text is not UTF-8".to_owned())?,
            read,
            seconds: exit.elapsed.as_secs_f64(),
            cpu: processor_time(&fs::read_to_string(errors).unwrap_or_default()),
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

/// The sum of what a driver writes with `-time`: a line `# cc1plus 1.12 0.03`
/// for each program it ran, with the seconds of the program and the system.
fn processor_time(said: &str) -> f64 {
    let lines = said.lines().filter(|line| line.starts_with("# "));
    let seconds = lines.flat_map(|line| line.rsplit(' ').take(2));
    let seconds = seconds.filter_map(|word| word.parse::<f64>().ok());
    seconds.filter(|s| s.is_finite()).fold(0.0, |all, s| all + s)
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
    e.bytes(std::env::var_os("PATH").unwrap_or_default().as_bytes());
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
    Some(Side { text, read, seconds: 0.0, cpu: 0.0, peak: 0 })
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
pub(super) fn library(read: &BTreeMap<PathBuf, Digest>) -> Result<Option<PathBuf>, String> {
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
