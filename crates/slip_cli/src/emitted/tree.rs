//! An image laid out for a compiler (`spec/landed/migrate/WP-713.md` §5).
//!
//! No compiler takes an overlay from every command line, so the image is a
//! tree of directories below one root: the changed files are written, and
//! everything else is a link to the source. A command is then turned into
//! the same command on that tree, with the option that takes the root out
//! of the paths a program can see.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::fs;
use std::io;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use slip_model::Command;
use slip_spelling::real_path;

use crate::image::{Next, path_part};

/// The image of one overlay. Dropping it removes the tree.
#[derive(Debug)]
pub(crate) struct Tree {
    root: PathBuf,
    /// The directories that are no links.
    dirs: BTreeSet<PathBuf>,
    changed: BTreeSet<PathBuf>,
}

/// `/a/b` as `a/b`.
fn below(path: &Path) -> &Path {
    path.strip_prefix("/").unwrap_or(path)
}

impl Tree {
    /// Lays the image out at `root`, which must not exist. `changed` are real
    /// paths with their new contents; `dirs`, real paths too, are the
    /// directories whose files a command may reach by a relative path.
    pub fn build(
        root: PathBuf,
        changed: &BTreeMap<PathBuf, Vec<u8>>,
        dirs: impl IntoIterator<Item = PathBuf>,
    ) -> io::Result<Self> {
        let mut all = BTreeSet::from([PathBuf::from("/")]);
        for dir in changed.keys().filter_map(|f| f.parent().map(Path::to_owned)).chain(dirs) {
            for dir in dir.ancestors() {
                if !all.insert(dir.to_owned()) {
                    break;
                }
            }
        }
        fs::create_dir_all(&root)?;
        // canonicalize: Slip has just made this directory by this name
        let root = fs::canonicalize(root)?;
        let tree = Self { root, dirs: all, changed: changed.keys().cloned().collect() };
        for dir in &tree.dirs {
            tree.lay(dir)?;
        }
        for (path, bytes) in changed {
            let to = tree.root.join(below(path));
            fs::write(&to, bytes)?;
            // `__TIMESTAMP__` is no difference of the image.
            let time = fs::metadata(path)?.modified()?;
            fs::File::options().write(true).open(&to)?.set_modified(time)?;
        }
        Ok(tree)
    }

    fn lay(&self, dir: &Path) -> io::Result<()> {
        let to = self.root.join(below(dir));
        if dir != Path::new("/") {
            fs::create_dir(&to)?;
        }
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            if self.dirs.contains(&path) || self.changed.contains(&path) {
                continue;
            }
            let link = entry.file_type()?.is_symlink();
            let target = link.then(|| real_path(&path).ok()).flatten();
            let target = target.and_then(|t| self.place(&t)).unwrap_or(path);
            symlink(target, to.join(entry.file_name()))?;
        }
        Ok(())
    }

    /// Where the tree has the real path `path`, if not only by a link to a
    /// whole directory.
    fn place(&self, path: &Path) -> Option<PathBuf> {
        let own = self.dirs.contains(path)
            || self.changed.contains(path)
            || (!path.is_dir() && path.parent().is_some_and(|p| self.dirs.contains(p)));
        own.then(|| self.root.join(below(path)))
    }

    /// The path in the source of a file of the tree, given by its real path.
    pub fn source_path(&self, path: &Path) -> Option<PathBuf> {
        path.strip_prefix(&self.root).ok().map(|p| Path::new("/").join(p))
    }

    /// `line` on the tree.
    pub fn line(&self, line: &Line) -> Line {
        let mut maps: BTreeMap<PathBuf, PathBuf> = BTreeMap::new();
        maps.insert(self.root.join(""), PathBuf::from("/"));
        let here = real_path(&line.directory).ok().and_then(|d| self.place(&d));
        let directory = here.unwrap_or_else(|| line.directory.clone());
        // Only for a shorter command line: a path that maps to itself changes nothing.
        if directory != line.directory {
            maps.insert(directory.join(""), line.directory.join(""));
        }
        let mut next = Next::None;
        let mut argv = line.argv.clone();
        for (i, word) in line.argv.iter().enumerate().skip(1) {
            let at = match i.cmp(&line.options) {
                Ordering::Less => path_part(word, &mut next).map(|(at, _)| at),
                Ordering::Equal => None,
                Ordering::Greater => Some(0),
            };
            let Some(at) = at.filter(|at| *at < word.len()) else { continue };
            let written = Path::new(OsStr::from_bytes(&word[at..]));
            let Some(new) = self.word(written, &line.directory, &directory) else { continue };
            argv[i] = [&word[..at], new.as_os_str().as_bytes()].concat();
            // A file names those that it includes by its own directory.
            let of = |path: &Path| match path.parent().filter(|p| !p.as_os_str().is_empty()) {
                Some(parent) => parent.join(""),
                None => PathBuf::new(),
            };
            if new.is_dir() {
                maps.insert(new.join(""), written.join(""));
            } else {
                maps.insert(of(&new), of(written));
            }
        }
        // Of two that fit, gcc takes the last and clang the longest.
        let mut maps: Vec<_> = maps.into_iter().collect();
        maps.sort_by_key(|(new, _)| new.as_os_str().len());
        let maps = maps.iter().map(|(new, written)| {
            let (new, written) = (new.as_os_str().as_bytes(), written.as_os_str().as_bytes());
            [b"-ffile-prefix-map=", new, b"=", written].concat()
        });
        let mut line = Line { directory, argv, options: line.options };
        line.add(maps);
        line
    }

    /// What to write for the path `written`, if it leads elsewhere now.
    fn word(&self, written: &Path, from: &Path, to: &Path) -> Option<PathBuf> {
        let real = settled(&from.join(written))?;
        let place = self.place(&real).unwrap_or(real);
        (settled(&to.join(written)).as_ref() != Some(&place)).then_some(place)
    }
}

/// The path with no link in it but its last part, if that is a file: a
/// compiler looks beside the name a file was opened by.
fn settled(path: &Path) -> Option<PathBuf> {
    if path.is_dir() {
        return real_path(path).ok();
    }
    Some(real_path(path.parent()?).ok()?.join(path.file_name()?))
}

impl Drop for Tree {
    fn drop(&mut self) {
        // What is left is removed with the run's scratch directory.
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// A command line in its directory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Line {
    pub directory: PathBuf,
    pub argv: Vec<Vec<u8>>,
    /// Where the options end: at `--`, or at the end.
    options: usize,
}

/// Options that say what to write and where, with the number of words that
/// belong to each.
const OUTPUT: [(&[u8], usize); 16] = [
    (b"-c", 1),
    (b"-S", 1),
    (b"-E", 1),
    (b"-fsyntax-only", 1),
    (b"-emit-llvm", 1),
    (b"-o", 2),
    (b"--output", 2),
    (b"-MF", 2),
    (b"-MT", 2),
    (b"-MQ", 2),
    (b"-MJ", 2),
    (b"--serialize-diagnostics", 2),
    (b"-serialize-diagnostics", 2),
    (b"-dumpdir", 2),
    (b"-dumpbase", 2),
    (b"-dumpbase-ext", 2),
];

/// How the words begin that write a file beside the output, print something,
/// or ask the compiler about itself.
const BESIDE: [&[u8]; 15] = [
    b"--coverage",
    b"-ftest-coverage",
    b"-fprofile-note",
    b"-fstack-usage",
    b"-fcallgraph-info",
    b"-fsave-optimization-record",
    b"-fopt-info",
    b"-fdump",
    b"-d",
    b"-time",
    b"-###",
    b"-print-",
    b"--print-",
    b"--version",
    b"--help",
];

/// How many words from this one on do not change what is emitted, or say
/// where it goes.
fn left_out(word: &[u8]) -> usize {
    if let Some((_, n)) = OUTPUT.iter().find(|(option, _)| word == *option) {
        return *n;
    }
    let joined: [&[u8]; 9] = [
        b"-o",
        b"--output=",
        b"-M",
        b"-save-temps",
        b"--save-temps",
        b"-ftime-trace",
        b"-fdiagnostics-color",
        b"-ggdb",
        b"-g",
    ];
    let kept: [&[u8]; 2] = [b"-gcc-", b"-objcmt"];
    let warning = word.starts_with(b"-W") && !word.starts_with(b"-Wp,");
    let out =
        joined.iter().any(|j| word.starts_with(j)) && !kept.iter().any(|k| word.starts_with(k));
    usize::from(warning || out)
}

/// How many words of a driver to one of its programs, from this one on, only
/// make it write a list of files or say where it writes.
fn left_out_of_passed(word: &[u8]) -> usize {
    let with_value: [&[u8]; 8] =
        [b"-MD", b"-MMD", b"-MF", b"-MT", b"-MQ", b"-dependency-file", b"-dependency-dot", b"-o"];
    let alone: [&[u8]; 5] = [b"-M", b"-MM", b"-MP", b"-MG", b"-MV"];
    if with_value.contains(&word) {
        return 2;
    }
    let joined: [&[u8]; 3] = [b"-MF", b"-MT", b"-MQ"];
    usize::from(alone.contains(&word) || joined.iter().any(|j| word.starts_with(j)))
}

/// `-Wp,<a>,<b>` without the parts that [`left_out_of_passed`] names; `None`
/// if nothing is left. Any other word stays.
fn passed(word: &[u8]) -> Option<Vec<u8>> {
    let Some(parts) = word.strip_prefix(b"-Wp,") else { return Some(word.to_vec()) };
    let mut parts = parts.split(|b| *b == b',');
    let mut kept = b"-Wp".to_vec();
    while let Some(part) = parts.next() {
        match left_out_of_passed(part) {
            0 => {
                kept.push(b',');
                kept.extend_from_slice(part);
            }
            1 => {}
            _ => {
                parts.next();
            }
        }
    }
    (kept.len() > 4).then_some(kept)
}

impl Line {
    /// The command that writes the assembly text of `command`.
    pub fn of(command: &Command) -> Self {
        let mut line = Self::without_output(command);
        if !line.argv.iter().any(|w| w.starts_with(b"-frandom-seed")) {
            line.add([b"-frandom-seed=slip".to_vec()]);
        }
        let add: [&[u8]; 4] = [b"-w", b"-fno-lto", b"-fno-verbose-asm", b"-S"];
        line.add(add.map(<[u8]>::to_vec));
        line
    }

    /// `command` with no word that says what to write, or where.
    fn without_output(command: &Command) -> Self {
        Self::without(command, left_out)
    }

    /// `command` to be asked which files it reads: without the words of
    /// [`OUTPUT`], those that write a file beside, and those that make the
    /// compiler do something else than compile. A Fortran compiler writes
    /// its modules even then, into the directory of `-J`. It takes one, so
    /// that of the command is only where it looks for them.
    pub fn question(command: &Command) -> Self {
        let mut line = Self::without(command, |word| {
            let beside = BESIDE.iter().any(|b| word.starts_with(b));
            left_out(word).max(usize::from(beside))
        });
        for word in line.argv.iter_mut().take(line.options).skip(1) {
            if word.starts_with(b"-J") {
                word[1] = b'I';
            }
        }
        line
    }

    fn without(command: &Command, left_out: impl Fn(&[u8]) -> usize) -> Self {
        let mut argv = Vec::with_capacity(command.argv.len() + 8);
        let mut words = command.argv.iter();
        argv.extend(words.next().cloned());
        let mut next = Next::None;
        let mut options = None;
        // The next word that is passed on is the value of one left out.
        let mut value_left_out = false;
        while let Some(word) = words.next() {
            // The value of an option is no option itself.
            let value = next != Next::None;
            if options.is_some() || value {
                next = Next::None;
                argv.push(word.clone());
                continue;
            }
            if word == b"--" {
                options = Some(argv.len());
                argv.push(word.clone());
                continue;
            }
            if word == b"-Xpreprocessor" || word == b"-Xclang" {
                let value = words.next();
                let n = value.map_or(0, |value| left_out_of_passed(value));
                if !std::mem::take(&mut value_left_out) {
                    value_left_out = n == 2;
                    if n == 0 {
                        argv.push(word.clone());
                        argv.extend(value.cloned());
                    }
                }
                continue;
            }
            let _ = path_part(word, &mut next);
            match left_out(word) {
                0 => argv.extend(passed(word)),
                1 => next = Next::None,
                _ => {
                    next = Next::None;
                    words.next();
                }
            }
        }
        let options = options.unwrap_or(argv.len());
        let directory = PathBuf::from(std::ffi::OsString::from_vec(command.directory.clone()));
        Self { directory, argv, options }
    }

    /// Leaves out each option `word`.
    pub fn leave_out(&mut self, word: &[u8]) {
        let mut at = 0;
        let options = self.options;
        self.argv.retain(|w| {
            at += 1;
            let out = at <= options && w == word;
            self.options -= usize::from(out);
            !out
        });
    }

    /// Adds options after the others.
    pub fn add(&mut self, words: impl IntoIterator<Item = Vec<u8>>) {
        let before = self.argv.len();
        self.argv.splice(self.options..self.options, words);
        self.options += self.argv.len() - before;
    }
}

/// The files that a driver of GCC and clang takes for headers by their names.
const HEADERS: [&[u8]; 9] =
    [b".h", b".hh", b".H", b".hp", b".hxx", b".hpp", b".HPP", b".h++", b".tcc"];

/// Those it gives to the assembler, preprocessed or not.
const ASSEMBLER: [&[u8]; 4] = [b".s", b".S", b".sx", b".asm"];

/// An input of a command and the language that the command says it has.
struct Input<'a> {
    path: &'a [u8],
    language: Option<&'a [u8]>,
}

impl Input<'_> {
    fn ends_in(&self, names: &[&[u8]]) -> bool {
        names.iter().any(|name| self.path.ends_with(name))
    }

    fn is_header(&self) -> bool {
        self.language.map_or_else(|| self.ends_in(&HEADERS), |l| l.ends_with(b"-header"))
    }

    fn is_assembler(&self) -> bool {
        self.language.map_or_else(|| self.ends_in(&ASSEMBLER), |l| l.starts_with(b"assembler"))
    }
}

/// The inputs of `command`, and whether its words stop the compiler before it
/// writes an object. The value of an option that is not known here is an input
/// too. `None` if a file has more words.
fn inputs(command: &Command) -> Option<(Vec<Input<'_>>, bool)> {
    let mut inputs = Vec::new();
    let (mut stops, mut goes_on) = (false, false);
    let mut language = None;
    let mut next = Next::None;
    let mut words = command.argv.iter().map(Vec::as_slice).skip(1);
    while let Some(word) = words.next() {
        if word.starts_with(b"@") {
            return None;
        }
        if next != Next::None {
            next = Next::None;
            continue;
        }
        if word == b"--" {
            inputs.extend(words.by_ref().map(|path| Input { path, language }));
            break;
        }
        if OUTPUT.contains(&(word, 2)) {
            words.next();
            continue;
        }
        let said = if word == b"-x" || word == b"--language" {
            words.next()
        } else {
            word.strip_prefix(b"-x").or_else(|| word.strip_prefix(b"--language="))
        };
        if said.is_some() {
            language = said.filter(|said| said != b"none");
            continue;
        }
        match word {
            // GCC takes `-emit-pch` alone for `-e mit-pch`.
            b"-Xclang" => stops |= words.next() == Some(b"-emit-pch"),
            b"-fsyntax-only" | b"--precompile" => stops = true,
            b"-fno-syntax-only" => goes_on = true,
            _ => {
                if path_part(word, &mut next).is_some() && !word.starts_with(b"-") {
                    inputs.push(Input { path: word, language });
                }
            }
        }
    }
    Some((inputs, stops && !goes_on))
}

/// Whether a compiler of a known family writes no object for `command`, by its
/// words: it makes a precompiled header or a module interface, or only checks.
/// GCC does not stop before the assembler for an assembler file, whatever the
/// words. It does not always stop for `-fmodule-only` either, so that is not
/// one of them.
pub(super) fn writes_no_object(command: &Command) -> bool {
    let Some((inputs, stops)) = inputs(command) else { return false };
    !inputs.is_empty()
        && (inputs.iter().all(Input::is_header) || stops && !inputs.iter().any(Input::is_assembler))
}

/// The assembler file that `command` gives to the assembler as it is written,
/// if that is its one input.
pub(super) fn read_as_written(command: &Command) -> Option<PathBuf> {
    let (inputs, _) = inputs(command)?;
    let [input] = &*inputs else { return None };
    let written =
        input.language.map_or_else(|| input.ends_in(&[b".s"]), |language| language == b"assembler");
    let directory = Path::new(OsStr::from_bytes(&command.directory));
    written.then(|| directory.join(OsStr::from_bytes(input.path)))
}

#[cfg(test)]
mod tests;
