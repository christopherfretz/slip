//! Derived and indeterminate rows at the publication gate
//! (`docs/wp/WP-609.md`, `spec/migrate.md` §8, `spec/verify.md` §4 step 3).
//!
//! A row that says that something changed rejects its reader, on whatever unit
//! it is, and so does a recorded part that differs. The proof is the program:
//! each one is compiled and run before the move and, when the run publishes a
//! change of it, after.
//!
//! The programs are the text files in `derived_rows/`. A program begins with
//! `//== <name> <standard> <before> <after>`: its exit value before the move and
//! after, `-` for an after where nothing is published, `unlinked` for a program
//! that does not link. An after `<ladders>/<engine>` says it for the site
//! ladders and for the judged engine where the two differ. It can be `held`: the
//! gate does not reject the program, and it is not published because verify does
//! not accept it, which stops the whole run (`spec/landed/migrate/WP-477.md`).
//! The rest of the line is why the ladders keep the program, see [`Run::why`]:
//! the first image of it that verify rejected, by the kind of the row and its
//! unit. The engine's row is not compared, only that it is a finding. The
//! engine's `-` and `held` speak of the first image it judged. A unit then stays
//! (WP-636), and the run goes on. Where it publishes the rest of the program,
//! the engine's end is `-+<after>`, which is what the program returned before,
//! see [`Run::kept_by_the_engine`]; of no other program is anything published
//! then. A program that something else refuses is so not taken for a proof of
//! the gate. `//stay` lines are its lines of the policy, `//cause` lines say why
//! the digest does not cover it, `//string` lines name the units with a literal
//! that the move changed, and `//-- <file>` begins each file of a program that
//! has several. A file `../<name>` is outside the owned tree: the migration
//! reads it and may not edit it.
//!
//! All programs of one text file are the readers of one migration of
//! `llvm::sys` to `llvm::msys`, which costs a fraction of one migration
//! each. Every program is in a namespace of its own name, has files of its
//! own and is judged alone, so that one reader's rejection cannot hide
//! another's wrong image.
//!
//! The site ladders and the judged engine run at C++23 alone, see
//! [`at_one_standard`], but for the fixtures that [`check_with`] is given whole.
//! A program that is there at another standard too is there for [`causes`]: the
//! ends of that line are not compared.

use std::io::Write as _;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use slip_model::Shard;
use slip_model::verdict::FindingKind;
use slip_verify::run::RECORDED_PART_COUNTER;

use super::emitted_images::{clang, gccs as gccs_of};
use super::*;

use super::wp463_ladders::{report, rows};
use super::wp584_operators::write_image;
use super::wp636_stays::gccs;

/// The standard at which the site ladders and the judged engine run: the one
/// that code moved by this tool is built with.
const ONE_STANDARD: &str = "c++23";

/// The exit value of a program; `None` when it does not link.
type Exit = Option<i32>;

/// What a run makes of a program.
#[derive(Clone, Copy, Debug, PartialEq)]
enum After {
    /// Nothing of it is published, as when the gate rejects it.
    Kept,
    /// The gate lets it pass, and verify not accepting it stops the run.
    Held,
    Published(Exit),
}

#[derive(Clone)]
struct Program<'a> {
    name: &'a str,
    standard: &'a str,
    before: Exit,
    /// With site ladders and with the judged engine.
    after: [After; 2],
    /// What it returns where the judged engine publishes the rest of it beside
    /// a unit that stays.
    rest: Option<Exit>,
    /// Why the site ladders keep it; empty where they do not.
    why: &'a str,
    stay: Vec<&'a str>,
    /// The causes of its `indeterminate` rows, sorted.
    causes: Vec<&'a str>,
    /// The units that verify lists under `strings` for its image, sorted.
    strings: Vec<&'a str>,
    /// The findings of the engine's first judgment, sorted: the kind, the node
    /// and its line (or header) of each. For a program that the ladders keep
    /// without giving up its reader, so that `why` has no row.
    engine_row: Option<&'a str>,
    /// By path from the owned tree: `<program>.cpp`, `<program>_<file>`, or
    /// `../<program>_<file>`.
    files: Vec<(String, String)>,
}

impl Program<'_> {
    /// Whether the main file that a summary names under `key` is one of the
    /// program.
    fn has(&self, reader: &Value, key: &str) -> bool {
        let main = get_str(reader, key).unwrap().rsplit('/').next().unwrap();
        self.files.iter().any(|(file, _)| file == main)
    }
}

fn programs(fixture: &str) -> Vec<Program<'_>> {
    let exit = |s: &str| (s != "unlinked").then(|| s.parse().unwrap());
    let mut out: Vec<Program<'_>> = Vec::new();
    for line in fixture.lines() {
        if let Some(head) = line.strip_prefix("//== ") {
            let mut fields = head.splitn(5, ' ');
            let [name, standard, before, after] = [(); 4].map(|()| fields.next().expect(head));
            let why = fields.next().unwrap_or("");
            out.push(Program {
                name,
                standard,
                before: exit(before),
                rest: after.split_once('+').map(|(_, rest)| exit(rest)),
                after: {
                    let after = after.split_once('+').map_or(after, |(after, _)| after);
                    let mut modes = after.split('/');
                    let ladders = modes.next().unwrap();
                    [ladders, modes.next().unwrap_or(ladders)].map(|after| match after {
                        "-" => After::Kept,
                        "held" => After::Held,
                        code => After::Published(exit(code)),
                    })
                },
                why,
                stay: Vec::new(),
                causes: Vec::new(),
                strings: Vec::new(),
                engine_row: None,
                files: Vec::new(),
            });
            continue;
        }
        // Before the first program: what the file is about.
        let Some(program) = out.last_mut() else { continue };
        if line.starts_with("//stay ") {
            program.stay.push(&line[2..]);
        } else if let Some(cause) = line.strip_prefix("//cause ") {
            program.causes.push(cause);
        } else if let Some(name) = line.strip_prefix("//string ") {
            program.strings.push(name);
        } else if let Some(row) = line.strip_prefix("//engine ") {
            program.engine_row = Some(row);
        } else if let Some(file) = line.strip_prefix("//-- ") {
            let (dir, file) = file.strip_prefix("../").map_or(("", file), |f| ("../", f));
            program.files.push((format!("{dir}{}_{file}", program.name), String::new()));
        } else {
            if program.files.is_empty() {
                program.files.push((format!("{}.cpp", program.name), String::new()));
            }
            let text = &mut program.files.last_mut().unwrap().1;
            text.push_str(line);
            text.push('\n');
        }
    }
    out
}

fn is_source(file: &str) -> bool {
    Path::new(file).extension().is_some_and(|e| e == "cpp")
}

/// Compiles, links and runs every program `wanted` holds of, four at a time.
fn exits(
    root: &Path,
    programs: &[&Program<'_>],
    image: Option<&Path>,
    wanted: impl Fn(&Program<'_>) -> bool + Sync,
) -> Vec<Option<Exit>> {
    let next = AtomicUsize::new(0);
    let work = || {
        let mut done = Vec::new();
        while let Some((i, p)) =
            Some(next.fetch_add(1, Ordering::Relaxed)).and_then(|i| Some((i, programs.get(i)?)))
        {
            if wanted(p) {
                done.push((i, exit(root, p, image)));
            }
        }
        done
    };
    let mut all = vec![None; programs.len()];
    thread::scope(|s| {
        let workers: Vec<_> = (0..4).map(|_| s.spawn(work)).collect();
        for worker in workers {
            for (i, exit) in worker.join().unwrap() {
                all[i] = Some(exit);
            }
        }
    });
    all
}

fn exit(root: &Path, program: &Program<'_>, image: Option<&Path>) -> Exit {
    let executable = root.join(program.name);
    let mut clang = oracle::oracle().link();
    clang.arg(format!("-std={}", program.standard)).arg("-w");
    if let Some(vfs) = image {
        clang.arg("-ivfsoverlay").arg(vfs);
    }
    for (file, _) in &program.files {
        if is_source(file) {
            clang.arg(root.join("src").join(file));
        }
    }
    let output = clang.arg("-o").arg(&executable).output().unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);
    if !output.status.success() {
        assert!(
            !errors.contains(" error: ") || errors.contains("linker command failed"),
            "{errors}"
        );
        return None;
    }
    let code = proc::program(&executable).status().unwrap().code().expect("the program crashed");
    fs::remove_file(executable).unwrap();
    Some(code)
}

/// One migration of `programs`, whose files are in `src` below `root`.
struct Run {
    root: PathBuf,
    summary: Value,
    out: String,
}

impl Run {
    fn new(root: PathBuf, programs: &[&Program<'_>], flags: &[&str]) -> Self {
        let src = root.join("src");
        fs::create_dir_all(&src).unwrap();
        let mut entries = Vec::new();
        let mut policy = String::new();
        for p in programs {
            for (file, text) in &p.files {
                fs::write(src.join(file), text).unwrap();
                if is_source(file) {
                    let cdb = write_cdb_standard(
                        &src,
                        oracle::oracle().as_command_word(),
                        &[file],
                        p.standard,
                    );
                    let one = fs::read_to_string(cdb).unwrap();
                    entries.push(one.trim().trim_matches(['[', ']']).trim().to_owned());
                }
            }
            for line in &p.stay {
                writeln!(policy, "{line}").unwrap();
            }
        }
        let db = root.join("compile_commands.json");
        fs::remove_file(src.join("compile_commands.json")).unwrap();
        fs::write(&db, format!("[\n{}\n]\n", entries.join(",\n"))).unwrap();
        fs::write(root.join("policy"), &policy).unwrap();
        let mut args =
            os(&["migrate", "run", "--from", "llvm::sys", "--to", "llvm::msys", "-j", "4"]);
        args.extend(one_pass(flags));
        for (flag, path) in [
            ("--db", db),
            ("--policy", root.join("policy")),
            ("--owned", src.clone()),
            ("--store", root.join("store")),
            ("--patch", root.join("patch")),
            ("--vfs", root.join("vfs.json")),
            ("--declared", root.join("declared")),
            ("--summary", root.join("summary.json")),
            ("--relative-to", src.clone()),
        ] {
            args.extend([flag.into(), path.into()]);
        }
        for (file, _) in programs.iter().flat_map(|p| &p.files) {
            if file.starts_with("../") {
                args.extend(["--readonly".into(), src.join(file).into()]);
            }
        }
        let (code, out, err) = run_slip_env(&args, Some("1"));
        assert_eq!(code, 0, "{}: {out}\n{err}", root.display());
        let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
        Self { root, summary, out }
    }

    /// Whether the gate rejected a reader of the program.
    fn rejected(&self, p: &Program<'_>) -> bool {
        let frozen = get_field(&self.summary, "frozen_observers").unwrap().as_array().unwrap();
        frozen.iter().any(|reader| {
            get_str(reader, "cause") == Some("verify_rejected") && p.has(reader, "main_path")
        })
    }

    /// What refused a program: of each of its readers that the run gave up,
    /// the first row of the first image that verify rejected, by kind and
    /// unit. A recorded part that differs is no row; the unit is then the
    /// first that is not recorded completely. A reader of a program with
    /// several is named before its row.
    fn why(&self, p: &Program<'_>) -> String {
        let store = Store::open(&self.root.join("store"), Access::Shared).unwrap();
        let plan = Digest::from_hex(get_str(&self.summary, "plan").unwrap()).unwrap();
        let frozen = get_field(&self.summary, "frozen_observers").unwrap().as_array().unwrap();
        let mut all = Vec::new();
        for reader in frozen.iter().filter(|reader| p.has(reader, "main_path")) {
            let cause = get_str(reader, "cause").unwrap();
            let observer = Digest::from_hex(get_str(reader, "observer").unwrap()).unwrap();
            let mut shards = (0..100u64).filter_map(|n| {
                let bytes = store.read_shard(&plan, Phase::Verify, (1 << 63) + n, &observer);
                Some(Shard::from_bytes(&bytes.unwrap()?).unwrap())
            });
            let row = match cause {
                "verify_rejected" => shards.find_map(|shard| rejecting(&shard)),
                _ => None,
            };
            let row = row.unwrap_or_else(|| format!("({cause})"));
            let main = get_str(reader, "main_path").unwrap().rsplit('/').next().unwrap();
            let several = p.files.iter().filter(|(file, _)| is_source(file)).count() > 1;
            all.push(if several { format!("{main}: {row}") } else { row });
        }
        all.sort();
        if all.is_empty() { "(no reader)".to_owned() } else { all.join(" + ") }
    }

    /// The readers because of which the run publishes nothing. A long list is
    /// cut.
    fn unaccepted(&self) -> Option<&[Value]> {
        let stopped = get_str(&self.summary, "stop_reason") == Some("reader_not_accepted");
        let patch = fs::read(self.root.join("patch")).unwrap_or_default();
        assert!(!stopped || patch.is_empty(), "{}", self.root.display());
        let list = stopped.then(|| get_field(&self.summary, "not_accepted").unwrap())?;
        get_field(list, "readers").unwrap().as_array()
    }

    /// The readers that the judged engine rejected at the end of its first
    /// search, each with whether it has a finding or verify alone refuses it.
    /// The run does not end `rejected` for them: what they need stays, and a
    /// run in which everything had to stay ends `base_verified` and publishes
    /// nothing, as `rejected` did.
    fn rejected_by_the_engine(&self) -> Vec<(&Value, bool)> {
        let control = report(&self.summary).get("judged_control").unwrap();
        let stop = get_str(&self.summary, "stop_reason").unwrap();
        let patch = fs::read(self.root.join("patch")).unwrap_or_default();
        assert!(stop == "refusal_free" || patch.is_empty(), "{stop}: {}", self.root.display());
        let Some(first) =
            rows(control, "stays").first().or((stop == "rejected").then_some(control))
        else {
            return Vec::new();
        };
        let readers = rows(first.get("unpublished").unwrap(), "readers");
        assert!(!readers.is_empty(), "{}", self.root.display());
        let finding = |row: &Value| get_str(row, "reason") == Some("finding");
        readers.iter().map(|r| (r, rows(r, "rows").iter().any(finding))).collect()
    }

    /// Of the programs that the engine rejected at first, the names of those
    /// with a change in the final image. Each returns there what it returned
    /// before, with Clang, GCC 14, and GCC 13 where it is installed.
    fn kept_by_the_engine<'a>(&self, programs: &[&Program<'a>]) -> Vec<&'a str> {
        let patch = fs::read_to_string(self.root.join("patch")).unwrap_or_default();
        let changed: Vec<_> = patch.lines().filter_map(|l| l.strip_prefix("+++ ")).collect();
        let changed = |file: &str| changed.iter().any(|l| l.rsplit('/').next() == Some(file));
        let mut programs = programs.to_vec();
        programs.retain(|p| p.files.iter().any(|(file, _)| changed(file)));
        if programs.is_empty() {
            return Vec::new();
        }
        let src = self.root.join("src");
        let image = write_image(&self.root, get_str(&self.summary, "overlay").unwrap());
        for (file, _) in programs.iter().flat_map(|p| &p.files) {
            if !file.starts_with("../") && !image.join(file).exists() {
                fs::copy(src.join(file), image.join(file)).unwrap();
            }
        }
        for p in &programs {
            assert!(p.rest.is_none_or(|rest| rest == p.before), "{}", p.name);
            for dir in [&src, &image] {
                for mut compiler in [oracle::oracle().link()].into_iter().chain(gccs()) {
                    let units = p.files.iter().map(|(file, _)| file).filter(|file| is_source(file));
                    let executable = self.root.join(format!("{}-rest", p.name));
                    compiler.arg(format!("-std={}", p.standard)).arg("-w");
                    compiler.args(units.map(|file| dir.join(file))).arg("-o").arg(&executable);
                    let out = compiler.output().unwrap();
                    let said = String::from_utf8_lossy(&out.stderr);
                    assert!(out.status.success(), "{compiler:?}: {said}");
                    let code = proc::program(&executable).status().unwrap().code();
                    assert_eq!(code, p.before, "{compiler:?} with a unit that stays: {patch}");
                }
            }
        }
        programs.iter().map(|p| p.name).collect()
    }

    /// The names of the files that the run changes.
    fn published_files(&self) -> Vec<String> {
        let patch = fs::read_to_string(self.root.join("patch")).unwrap_or_default();
        let files = patch.lines().filter_map(|l| l.strip_prefix("+++ "));
        let mut files: Vec<_> = files.map(|l| l.rsplit('/').next().unwrap().to_owned()).collect();
        files.sort_unstable();
        files
    }

    /// How many changed texts the comparison of the compiled programs lists for `p`.
    fn texts(&self, p: &Program<'_>) -> usize {
        let readers = get_field(&self.summary, "emitted").unwrap().as_array().unwrap();
        let of_it = readers.iter().filter(|reader| p.has(reader, "main"));
        of_it.map(|reader| rows(reader, "texts").len()).sum()
    }

    /// What `slip verify` lists under `strings` for each of `programs`, by name:
    /// the units that it accepts with a changed literal, by the rule for a
    /// stringised macro argument (`spec/verify.md` §4.4). It verifies each. The
    /// list goes by the unit's key, and many programs have a `main()`, so each
    /// program has its own report.
    fn strings(&self, programs: &[&Program<'_>]) -> Vec<Vec<String>> {
        let store = self.root.join("strings-store");
        let mut args = os(&["parse", "-j", "1"]);
        for (flag, path) in [
            ("--db", self.root.join("compile_commands.json")),
            ("--owned", self.root.join("src")),
            ("--store", store.clone()),
        ] {
            args.extend([flag.into(), path.into()]);
        }
        for (file, _) in programs.iter().flat_map(|p| &p.files) {
            if file.starts_with("../") {
                args.extend(["--readonly".into(), self.root.join("src").join(file).into()]);
            }
        }
        let (code, out, err) = run_slip_env(&args, None);
        assert_eq!(code, 0, "{}: {out}\n{err}", self.root.display());
        let plan = out.lines().find_map(|l| l.strip_prefix("plan ")).expect("a plan");
        let overlay = get_str(&self.summary, "overlay").expect("an image");
        let id = Digest::from_hex(overlay).unwrap();
        wp343_publish_overlay(&self.root.join("store"), &store, &id);
        let units = get_field(&self.summary, "units").unwrap().as_array().unwrap();
        let one = |p: &&Program<'_>| {
            let own: Vec<_> = units
                .iter()
                .filter(|unit| p.has(unit, "main_path"))
                .map(|unit| get_str(unit, "observer").unwrap())
                .collect();
            assert!(!own.is_empty(), "{}: no unit", p.name);
            let selection = self.root.join(format!("{}-observers", p.name));
            fs::write(&selection, own.join("\n")).unwrap();
            let report = self.root.join(format!("{}-report.json", p.name));
            let mut args = os(&["verify", "--round", "1", "-j", "1", "--plan", plan]);
            args.extend(os(&["--overlay", overlay]));
            for (flag, path) in [
                ("--store", &store),
                ("--declared", &self.root.join("declared")),
                ("--harness-selection", &selection),
                ("--report", &report),
            ] {
                args.extend([flag.into(), path.into()]);
            }
            let (code, out, err) = run_slip_env(&args, Some("1"));
            // The edits of the other programs have no reader here, so the whole
            // is `not_verified`. The program's own readers are verified.
            assert!(matches!(code, 0 | 1), "{}: {out}\n{err}", p.name);
            let report = json::parse(&fs::read(&report).unwrap()).unwrap();
            let observers = get_field(&report, "observers").unwrap();
            assert_eq!(get_u64(observers, "selected"), Some(own.len() as u64), "{}", p.name);
            assert_eq!(get_u64(observers, "verified"), Some(own.len() as u64), "{}", p.name);
            let Some(strings) = get_field(&report, "strings") else { return Vec::new() };
            let names = rows(strings, "listed").iter().map(|row| get_str(row, "name").unwrap());
            let mut names: Vec<_> = names.map(str::to_owned).collect();
            names.sort_unstable();
            names
        };
        programs.iter().map(one).collect()
    }

    /// The result of each program of a run that publishes. One of them has to
    /// be published, or "kept" says nothing.
    fn published(&self, programs: &[&Program<'_>]) -> Vec<After> {
        let patch = fs::read_to_string(self.root.join("patch")).unwrap();
        let changed: Vec<&str> = patch
            .lines()
            .filter_map(|l| l.strip_prefix("+++ "))
            .map(|l| l.rsplit('/').next().unwrap())
            .collect();
        let published =
            |p: &Program<'_>| p.files.iter().any(|(f, _)| changed.contains(&f.as_str()));
        let after = exits(&self.root, programs, Some(&self.root.join("vfs.json")), published);
        let after: Vec<_> =
            after.into_iter().map(|exit| exit.map_or(After::Kept, After::Published)).collect();
        let published = after.iter().any(|after| matches!(after, After::Published(_)));
        assert!(published || !after.contains(&After::Kept), "{}: no control", self.root.display());
        after
    }
}

/// The first row of a verdict that says that something changed.
pub(super) fn rejecting(shard: &Shard) -> Option<String> {
    let verdict = shard.verdict.as_ref()?;
    assert_eq!(verdict.findings.len() as u64, verdict.total, "the shard has not every row");
    let first = |wanted: fn(FindingKind) -> bool| {
        let rows = verdict.findings.iter().filter(|f| wanted(f.kind));
        rows.map(|f| (f.kind.rank(), f.kind, &f.name)).min_by_key(|&(rank, _, name)| (rank, name))
    };
    let incomplete = |kind: FindingKind| {
        matches!(kind, FindingKind::Indeterminate | FindingKind::DerivedIndeterminate)
    };
    if shard.by_outcome.is_some() {
        return None;
    }
    let kind = |kind| match kind {
        FindingKind::Changed => "changed",
        FindingKind::Removed => "removed",
        FindingKind::Added => "added",
        FindingKind::DerivedChanged => "derived_changed",
        FindingKind::DerivedOnlyPre => "derived_only_pre",
        FindingKind::DerivedOnlyPost => "derived_only_post",
        FindingKind::SideEffectUnplaced => "side_effect_unplaced",
        FindingKind::Indeterminate | FindingKind::DerivedIndeterminate => "recorded_part_differs",
    };
    let definite = first(|kind| {
        !matches!(kind, FindingKind::Indeterminate | FindingKind::DerivedIndeterminate)
    });
    let differs = shard.counters.iter().any(|c| c.name == RECORDED_PART_COUNTER && c.value > 0);
    let row = definite.or_else(|| differs.then(|| first(incomplete)).flatten());
    row.map(|(_, k, name)| format!("{} {name}", kind(k)))
}

/// The findings of a reader that the judged engine rejected. The summary has them
/// by an id that has the path of the scratch in it, so they are sorted. A row in a header
/// of the library has the header's name for the line, which differs between versions.
fn findings(reader: &Value) -> String {
    let rows = rows(reader, "rows").iter();
    let rows = rows.filter(|r| get_str(r, "reason") == Some("finding"));
    let mut found: Vec<_> = rows
        .map(|row| {
            let evidence = get_field(row, "evidence").unwrap();
            let at = get_field(evidence, "pre").unwrap();
            let [kind, node] = [get_str(evidence, "kind"), get_str(at, "node")].map(Option::unwrap);
            let path = Path::new(get_str(at, "path").unwrap());
            if path.starts_with("/usr") {
                return format!("{kind} {node} {}", path.file_name().unwrap().display());
            }
            format!("{kind} {node} {}", get_u64(at, "line").unwrap())
        })
        .collect();
    found.sort_unstable();
    found.join(", ")
}

/// What the judged engine does with all programs of a database at once: how many
/// readers its first judgment refuses, and the files that it publishes in the
/// end. A refused program keeps what its readers read (WP-636) and is
/// `unchanged` then (WP-623), so it does not keep the others back, and none of
/// its files may appear here, but for the rest that its first line names.
fn at_once(tag: &str) -> (usize, Vec<String>) {
    let all = include_str!("derived_rows/engine_at_once.txt");
    let mut words = all
        .lines()
        .map(str::split_whitespace)
        .find_map(|mut words| (words.next() == Some(tag)).then_some(words))
        .unwrap_or_else(|| panic!("{tag}: not in engine_at_once.txt"));
    let refused = words.next().unwrap().parse().unwrap();
    (refused, words.map(str::to_owned).collect())
}

/// The programs that the site ladders and the engine run, all at one standard:
/// those of C++23, and those that no other program of the fixture repeats at
/// C++23.
fn at_one_standard<'a>(programs: &[Program<'a>]) -> Vec<Program<'a>> {
    let base = |p: &Program<'a>| {
        ["_17", "_20", "_23"].iter().find_map(|end| p.name.strip_suffix(end)).unwrap_or(p.name)
    };
    let there: Vec<_> = programs.iter().filter(|p| p.standard == ONE_STANDARD).map(base).collect();
    let mut all = programs.to_vec();
    all.retain(|p| p.standard == ONE_STANDARD || !there.contains(&base(p)));
    for p in &mut all {
        p.standard = ONE_STANDARD;
    }
    all
}

/// The options of the site ladders for the fixture `tag`. They go by the rows alone, but
/// where the comparison of the compiled code has to list the texts.
fn ladders(tag: &str) -> &'static [&'static str] {
    match tag {
        "documented" => &["--site-ladders", "--judge-rounds", "20"],
        _ => &["--site-ladders", "--judge-rounds", "20", "--records-only"],
    }
}

/// The same of the judged engine. For a program of three more fixtures the comparison
/// names what stays, and the rest is published (WP-799).
fn engine(tag: &str) -> &'static [&'static str] {
    match tag {
        "documented" | "library" | "entity" | "one-image" => &["--judged-control"],
        _ => &["--judged-control", "--records-only"],
    }
}

/// Runs the programs of `fixture` as one migration with site ladders and one
/// with the judged engine, as [`ladders`] and [`engine`] say, and compares each
/// program's own result with what its
/// first line says, which must be `right` for this fixture. Where readers stop
/// the run with site ladders or with the engine, their programs are held, or
/// kept if the gate gave the reader up, as the summary says; the others are run
/// again without them. The program `control_<...>` of a fixture moves and is
/// right: it shows that the run published, so that nothing of another program
/// is a result.
fn check(tag: &str, fixture: &str, right: impl Fn(&Program<'_>) -> bool) {
    let programs = programs(fixture);
    check_with(tag, &at_one_standard(&programs), right);
}

/// As [`check`], of the programs that are `wanted` and the controls.
fn check_some(
    tag: &str,
    fixture: &str,
    wanted: impl Fn(&Program<'_>) -> bool,
    right: impl Fn(&Program<'_>) -> bool,
) {
    let mut programs = programs(fixture);
    programs.retain(|p| p.name.starts_with("control_") || wanted(p));
    check_with(tag, &at_one_standard(&programs), right);
}

/// As [`check`], of `programs`, each at its own standard.
fn check_with(tag: &str, programs: &[Program<'_>], right: impl Fn(&Program<'_>) -> bool) {
    let right = |p: &Program<'_>| if p.name.starts_with("control_") { moved(p) } else { right(p) };
    for p in programs {
        assert!(right(p), "{tag}: {} does not belong here", p.name);
    }
    let root = test_root(&format!("wp609-{tag}"));
    let mut wrong = Vec::new();
    // A fixture that names a changed literal names each of them.
    let strings = programs.iter().any(|p| !p.strings.is_empty());
    let mut compare = |mode: usize, run: &Run, results: Vec<(&Program<'_>, After)>| {
        if strings {
            let is_published = |after: &After| matches!(after, After::Published(_));
            let published: Vec<_> =
                results.iter().filter(|(_, after)| is_published(after)).map(|(p, _)| *p).collect();
            for (p, listed) in published.iter().zip(run.strings(&published)) {
                let texts = run.texts(p);
                if listed != p.strings || texts != usize::from(!listed.is_empty()) {
                    let mode = ["ladders", "engine"][mode];
                    wrong.push(format!("{}, {mode}: strings {listed:?}, {texts} text(s)", p.name));
                }
            }
        }
        for (p, after) in results {
            let why = if after == After::Kept { run.why(p) } else { String::new() };
            let other = mode == 0 && after == After::Kept && why != p.why;
            if after != p.after[mode] || other {
                let mode = ["ladders", "engine"][mode];
                wrong.push(format!("{}, {mode}: {after:?} {why}", p.name));
            }
        }
    };

    let mut left: Vec<_> = programs.iter().collect();
    for again in 0.. {
        let run = Run::new(root.join(format!("ladders-{again}")), &left, ladders(tag));
        if again == 0 {
            for (p, exit) in left.iter().zip(exits(&run.root, &left, None, |_| true)) {
                assert_eq!(exit, Some(p.before), "{tag}: {} before, {}", p.name, p.standard);
            }
        }
        let Some(unaccepted) = run.unaccepted() else {
            compare(0, &run, left.iter().copied().zip(run.published(&left)).collect());
            break;
        };
        let (stopped, rest): (Vec<_>, Vec<_>) =
            left.into_iter().partition(|p| unaccepted.iter().any(|reader| p.has(reader, "main")));
        assert!(!stopped.is_empty(), "{tag}: {unaccepted:?}");
        let result = |p| if run.rejected(p) { After::Kept } else { After::Held };
        compare(0, &run, stopped.into_iter().map(|p| (p, result(p))).collect());
        left = rest;
        if left.is_empty() {
            break;
        }
    }

    let mut left: Vec<_> = programs.iter().collect();
    for again in 0.. {
        let run = Run::new(root.join(format!("engine-{again}")), &left, engine(tag));
        let rejected = run.rejected_by_the_engine();
        if again == 0 {
            let first = (rejected.len(), run.published_files());
            assert_eq!(first, at_once(tag), "{tag}: readers refused at first, files published");
            for p in left.iter().filter(|p| p.engine_row.is_some()) {
                let reader = rejected.iter().find(|(reader, _)| p.has(reader, "main"));
                let row = reader.map(|(reader, _)| findings(reader));
                assert_eq!(row.as_deref(), p.engine_row, "{tag}: {}", p.name);
            }
        }
        if rejected.is_empty() {
            compare(1, &run, left.iter().copied().zip(run.published(&left)).collect());
            break;
        }
        let has = |p: &Program<'_>| rejected.iter().any(|(reader, _)| p.has(reader, "main"));
        let (stopped, rest): (Vec<_>, Vec<_>) = left.into_iter().partition(|p| has(p));
        assert!(!stopped.is_empty(), "{tag}: {rejected:?}");
        let finding = |p: &Program<'_>| rejected.iter().any(|&(r, f)| f && p.has(r, "main"));
        let again = root.join(format!("engine-{again}-beside"));
        let kept = kept_by_the_engine(&again, &run, &stopped, engine(tag));
        let named: Vec<_> = stopped.iter().filter(|p| p.rest.is_some()).map(|p| p.name).collect();
        assert_eq!(kept, named, "{tag}: the programs of which a rest is published");
        let result = |p| if finding(p) { After::Kept } else { After::Held };
        compare(1, &run, stopped.into_iter().map(|p| (p, result(p))).collect());
        left = rest;
        if left.is_empty() {
            break;
        }
    }
    assert!(wrong.is_empty(), "{tag}: {} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

/// Which of the programs that the engine rejected at first it publishes a rest
/// of. It publishes nothing at all beside a reader that it still rejects at the
/// end, so the others are then run again without that one's program.
fn kept_by_the_engine<'a>(
    again: &Path,
    run: &Run,
    stopped: &[&Program<'a>],
    options: &[&str],
) -> Vec<&'a str> {
    let stop = get_str(&run.summary, "stop_reason").unwrap();
    if stop != "rejected" {
        assert!(["refusal_free", "base_verified"].contains(&stop), "{stop}: {}", again.display());
        return run.kept_by_the_engine(stopped);
    }
    let control = report(&run.summary).get("judged_control").unwrap();
    let last = rows(control.get("unpublished").unwrap(), "readers");
    let mut rest = stopped.to_vec();
    rest.retain(|p| !last.iter().any(|reader| p.has(reader, "main")));
    assert!(rest.len() < stopped.len(), "{}: {last:?}", again.display());
    if rest.is_empty() {
        return Vec::new();
    }
    let run = Run::new(again.to_owned(), &rest, options);
    kept_by_the_engine(&again.join("again"), &run, &rest, options)
}

/// The causes of the `indeterminate` rows that verify gives a program when
/// nothing in it changes. It has one `.cpp` file.
fn causes(root: &Path, program: &Program<'_>) -> Vec<String> {
    let root = root.join(format!("cause-{}", program.name));
    let (pre, post) = (root.join("pre"), root.join("post"));
    let src = pre.join("src");
    for tree in [&src, &post.join("src")] {
        fs::create_dir_all(tree).unwrap();
        for (file, text) in &program.files {
            fs::write(tree.join(file), text).unwrap();
        }
    }
    let main: Vec<_> =
        program.files.iter().map(|(file, _)| file.as_str()).filter(|f| is_source(f)).collect();
    assert_eq!(main.len(), 1, "{}: {main:?}", program.name);
    let db = write_cdb_standard(&src, oracle::oracle().as_command_word(), &main, program.standard);
    let slip = |command: &[&str], paths: &[(&str, &Path)]| {
        let mut args = os(command);
        args.extend(paths.iter().flat_map(|(flag, path)| [flag.into(), path.into()]));
        run_slip_env(&args, None)
    };
    let store = root.join("store");
    let (code, out, err) =
        slip(&["parse", "-j", "1"], &[("--db", &db), ("--owned", &src), ("--store", &store)]);
    assert_eq!(code, 0, "{}: {out}\n{err}", program.name);
    let plan = out.lines().find_map(|l| l.strip_prefix("plan ")).expect("a plan");
    let report = root.join("report.json");
    slip(
        &["verify", "-j", "1", "--findings", "1000", "--plan", plan],
        &[("--root", &pre), ("--post", &post), ("--store", &store), ("--report", &report)],
    );
    let report = json::parse(&fs::read(report).unwrap()).unwrap();
    let observers = get_field(&report, "observers").unwrap();
    assert_eq!(get_u64(observers, "unverifiable"), Some(0), "{}", program.name);
    let groups = get_field(get_field(&report, "findings").unwrap(), "groups").unwrap();
    let Value::Array(groups) = groups else { panic!("the groups are a list") };
    let mut causes: Vec<_> = groups
        .iter()
        .filter(|g| get_str(g, "kind") == Some("indeterminate"))
        .map(|g| get_str(g, "cause").expect("a cause").to_owned())
        .collect();
    causes.sort();
    causes.dedup();
    causes
}

/// Nothing of the program is published.
fn kept(p: &Program<'_>) -> bool {
    p.after == [After::Kept; 2]
}

/// The gate rejects the program, and only the engine publishes it, with another
/// spelling, so that it does what it did.
fn respelled(p: &Program<'_>) -> bool {
    p.after == [After::Kept, After::Published(p.before)]
}

/// The program is published and does what it did, with site ladders; the engine
/// publishes it so or not at all.
fn moved(p: &Program<'_>) -> bool {
    p.after[0] == After::Published(p.before) && harmless(p, p.after[1])
}

/// Nothing is published that means anything else.
fn harmless(p: &Program<'_>, after: After) -> bool {
    !matches!(after, After::Published(exit) if exit != p.before)
}

/// The gate does not reject the program. The site ladders hold it where verify
/// does not accept it.
fn passed(p: &Program<'_>) -> bool {
    (p.after[0] == After::Held && harmless(p, p.after[1])) || moved(p)
}

/// What is published of the program does something else: a known wrong image.
fn changed(p: &Program<'_>) -> bool {
    p.after.iter().all(|after| matches!(after, After::Published(exit) if *exit != p.before))
}

/// The gate does not reject the program, but verify does not accept it, so the
/// site ladders and the engine hold it.
fn held(p: &Program<'_>) -> bool {
    p.after == [After::Held; 2]
}

/// Some of the program stays, and nothing of it means anything else.
fn lost(p: &Program<'_>) -> bool {
    p.after.contains(&After::Kept) && p.after.iter().all(|&after| harmless(p, after))
}

#[test]
fn a_changed_row_rejects() {
    let _back_out = back_out::back_out();
    check("entity", include_str!("derived_rows/entity.txt"), kept);
    check("one-image", include_str!("derived_rows/one_image.txt"), kept);
    check("indeterminate", include_str!("derived_rows/indeterminate.txt"), kept);
}

/// WP-1088: the programs `dir_*` of `entity.txt`, where the run can edit the directive.
#[test]
fn wp1088_a_directive_that_brings_an_operator_is_written() {
    check("directive", include_str!("derived_rows/directive.txt"), moved);
}

/// One pass over a closed world publishes the image of `name` alone, and prints
/// the `rows` of the records that an equal outcome digest overrules. The exit
/// values are those before the move and after, with Clang and with GCC.
fn limit(fixture: &str, name: &str, clang: [i32; 2], gnu: [i32; 2], overruled: &[String]) {
    let mut programs = programs(fixture);
    programs.retain(|p| p.name == name);
    let [p] = &programs[..] else { panic!("{name}") };
    let root = test_root(&format!("wp609-limit-{name}"));
    let run = Run::new(root.join("one-pass"), &[p], &ONE_PASS);
    assert_eq!(exits(&run.root, &[p], None, |_| true), [Some(Some(clang[0]))], "{name}");
    assert_eq!(run.published(&[p]), [After::Published(Some(clang[1]))], "{name}");
    let image = write_image(&run.root, get_str(&run.summary, "overlay").unwrap());
    let file = format!("{name}.cpp");
    for (dir, value) in [run.root.join("src"), image].iter().zip(gnu) {
        for mut gcc in gccs() {
            let program = run.root.join("gnu-program");
            gcc.arg(format!("-std={}", p.standard)).arg("-w").arg(dir.join(&file));
            let out = gcc.arg("-o").arg(&program).output().unwrap();
            assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
            let code = proc::program(&program).status().unwrap().code();
            assert_eq!(code, Some(value), "{gcc:?}");
        }
    }
    let line = "records overruled by an equal outcome digest: ";
    let line = run.out.lines().find_map(|l| l.strip_prefix(line)).expect(&run.out);
    let told = format!("/{file}: {} row(s): {}", overruled.len(), overruled.join("; "));
    assert!(line.ends_with(&told), "{told}: {line}");
}

/// A stated limit of the one pass (WP-1018): an equal outcome digest overrules
/// the records, and it does not cover a definition with an assembler label that
/// only one image has. The images are published and are wrong with Clang. The
/// test turns when the digest covers such a definition.
#[test]
fn limit_label_only_one_image_has_overrules_two_rows() {
    let fixture = include_str!("derived_rows/one_image.txt");
    for (name, clang, kind, member) in [
        ("pre_asm_label_var", [50, 7], "DerivedOnlyPre", "r"),
        ("post_asm_label_var", [7, 50], "DerivedOnlyPost", "r"),
        ("pre_asm_label_fn", [50, 7], "DerivedOnlyPre", "r()"),
        ("post_asm_label_fn", [7, 50], "DerivedOnlyPost", "r()"),
    ] {
        let of = format!("llvm::msys::{name}::E");
        let overruled = [
            format!("DerivedChanged k<{of}>({of})::<operands>"),
            format!("{kind} Reg<{of}>::{member}::<definition>"),
        ];
        limit(fixture, name, clang, [7, 7], &overruled);
    }
}

/// A stated limit of the one pass (WP-1018): an equal outcome digest overrules
/// the records, and it does not cover a friend that only one image defines. The
/// images are published and are wrong with GCC; Clang gives 7 for both. The test
/// turns when the digest covers such a definition.
#[test]
fn limit_friend_only_one_image_defines_overrules_three_rows() {
    let fixture = include_str!("derived_rows/other_callee.txt");
    for (name, gnu) in [("pre_friend_auto_req", [50, 7]), ("post_friend_auto_req", [7, 50])] {
        let of = format!("llvm::msys::{name}::E");
        let overruled = [
            format!("DerivedChanged flag(Tag<{of}>)"),
            format!("DerivedChanged k<{of}>({of})::<operands>"),
            format!("SideEffectUnplaced flag(Tag<{of}>)::<injected_friend>"),
        ];
        limit(fixture, name, [7, 7], gnu, &overruled);
    }
}

/// No unit is exempt: what a lookup found is a row like any other.
#[test]
fn a_changed_row_of_an_operand_or_a_substitution_rejects() {
    let _back_out = back_out::back_out();
    check("closures", include_str!("derived_rows/closures_in_types.txt"), |p| {
        if p.name.starts_with("closure_") { respelled(p) } else { kept(p) }
    });
    let twins = |right: fn(&str) -> bool| {
        move |p: &Program<'_>| if right(p.name) { moved(p) } else { kept(p) }
    };
    let fixture = include_str!("derived_rows/unevaluated_lambdas.txt");
    check("lambdas", fixture, |p| if p.name.contains("_same_") { lost(p) } else { kept(p) });
    let fixture = include_str!("derived_rows/lookup_places.txt");
    check("places", fixture, twins(|name| name.starts_with("same_")));
    let fixture = include_str!("derived_rows/strings.txt");
    check("strings", fixture, twins(|name| name.starts_with("plain_")));
}

#[test]
fn a_recorded_part_that_differs_rejects() {
    let _back_out = back_out::back_out();
    check("recorded", include_str!("derived_rows/recorded_part_differs.txt"), |p| {
        if p.name.starts_with("plain_") { moved(p) } else { kept(p) }
    });
}

/// A unit that is not recorded completely may differ in nothing but the
/// candidates a lookup met. That is no reason to accept it: with exactly this
/// difference the wrong programs change their value. `right_` is the cost.
#[test]
fn a_candidate_met_in_one_image_only_rejects() {
    let _back_out = back_out::back_out();
    check("found-sets", include_str!("derived_rows/found_sets.txt"), |p| {
        if p.name.starts_with("right_") { lost(p) } else { kept(p) }
    });
}

/// A failed attempt in a lambda or in a member function of a local class,
/// which have no unit of their own, is judged with the function that writes
/// them: the `right_` programs move, their `wrong_` twins do not.
#[test]
fn an_attempt_in_a_local_declaration_is_judged_with_its_function() {
    let _back_out = back_out::back_out();
    check("holder", include_str!("derived_rows/holder_without_unit.txt"), |p| {
        if p.name.starts_with("wrong_") { kept(p) } else { moved(p) }
    });
}

/// The programs of `fixture` at `standard`, in both modes. What the engine
/// publishes also returns the same with GCC 14, and with GCC 13 where it is
/// installed.
fn check_standard(tag: &str, fixture: &str, standard: &str, right: impl Fn(&Program<'_>) -> bool) {
    let mut programs = programs(fixture);
    programs.retain(|p| p.name.ends_with(standard) || p.name.starts_with("control_"));
    let tag = format!("{tag}-{standard}");
    check_with(&tag, &programs, right);
    if oracle::find_subject(&["g++-13"]).is_none() {
        let said =
            format!("\n*** SKIPPED: {tag}, the values with GCC 13. No g++-13 on PATH. ***\n");
        std::io::stderr().write_all(said.as_bytes()).unwrap();
    }
    programs.retain(|p| p.after[1] == After::Published(p.before));
    let all: Vec<_> = programs.iter().collect();
    let root = test_root(&format!("{tag}-gcc"));
    let run = Run::new(root.join("engine"), &all, &["--judged-control"]);
    assert_eq!(run.kept_by_the_engine(&all).len(), all.len(), "{tag}");
}

/// The same wherever a call can be written.
fn local_places(standard: &str) {
    let fixture = include_str!("derived_rows/local_places.txt");
    check_standard("local-places", fixture, standard, |p| match p.name {
        name if name.starts_with("right_concept_lambda") => p.after[1] == After::Held,
        name if name.starts_with("right_") => moved(p),
        _ => p.after[1] == After::Kept,
    });
}

/// A function or variable that only a body declares moves with the text of that
/// body, and does not stop the run of its reader or of the others.
fn block_scope(standard: &str) {
    check_standard("block-scope", include_str!("derived_rows/block_scope.txt"), standard, |p| {
        p.after == [After::Published(p.before); 2]
    });
}

#[test]
fn a_block_scope_declaration_moves_with_its_function_17() {
    block_scope("17");
}

#[test]
fn a_block_scope_declaration_moves_with_its_function_20() {
    block_scope("20");
}

#[test]
fn a_block_scope_declaration_moves_with_its_function_23() {
    block_scope("23");
}

#[test]
fn a_failed_attempt_is_judged_where_it_is_written_17() {
    let _back_out = back_out::back_out();
    local_places("17");
}

#[test]
fn a_failed_attempt_is_judged_where_it_is_written_20() {
    let _back_out = back_out::back_out();
    local_places("20");
}

#[test]
fn a_failed_attempt_is_judged_where_it_is_written_23() {
    let _back_out = back_out::back_out();
    local_places("23");
}

/// The row is on the unit WP-611 gives such a body (`spec/digest.md` §2.2).
/// Without that unit the change is in an operand unit, or in no row.
#[test]
fn a_body_of_a_local_type_rejects() {
    let _back_out = back_out::back_out();
    check("local-bodies", include_str!("derived_rows/local_bodies.txt"), kept);
}

#[test]
fn a_body_of_a_local_type_that_keeps_its_meaning_moves() {
    check("local-right", include_str!("derived_rows/local_bodies_right.txt"), moved);
}

/// The same in a function template.
#[test]
fn a_body_of_a_local_type_in_a_template_rejects() {
    let _back_out = back_out::back_out();
    let fixture = include_str!("derived_rows/local_bodies_in_templates.txt");
    check(
        "local-templates",
        fixture,
        |p| {
            if p.name.contains("_same_") { moved(p) } else { kept(p) }
        },
    );
}

/// The programs `form` of `front_end_errors.txt`: the compiler builds them, the
/// front end reports `error`, and nothing is published.
fn front_end_error(form: &str, error: &str) {
    let programs = programs(include_str!("derived_rows/front_end_errors.txt"));
    let programs: Vec<_> = programs
        .iter()
        .filter(|p| p.name.rsplit_once('_').is_some_and(|(name, _)| name == form))
        .collect();
    assert_eq!(programs.len(), 2, "C++20 and C++23");
    for p in programs {
        let root = test_root(&format!("wp611-front-end-{}", p.name));
        write_files(&root, p, str::to_owned);
        assert_eq!(exit(&root, p, None), p.before, "{}", p.name);
        stops(&root, p, "one-pass", &ONE_PASS, error);
    }
}

/// Writes the files of `p`, those of its owned tree after `edit`.
fn write_files(root: &Path, p: &Program<'_>, edit: impl Fn(&str) -> String) {
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    for (file, text) in &p.files {
        let text = if file.starts_with("../") { text.clone() } else { edit(text) };
        fs::write(src.join(file), text).unwrap();
    }
}

/// The run of everything in `root` with `flags` stops with `error` and
/// publishes nothing.
fn stops(root: &Path, p: &Program<'_>, mode: &str, flags: &[&str], error: &str) {
    let compiler = oracle::oracle().as_command_word();
    let (code, out, err) = run_nothing_published(root, p, mode, flags, compiler);
    assert_eq!(code, 1, "{}, {mode}: {out}\n{err}", p.name);
    assert!(err.contains(error), "{}, {mode}: {err}", p.name);
}

/// [`stops`] with a command in the database that Slip cannot read, so the run does not
/// see every compile.
fn stops_with_a_command_left_out(root: &Path, p: &Program<'_>, mode: &str, flags: &[&str]) {
    let dir = root.join("left_out");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("other.cpp"), "int other_build;\n").unwrap();
    let db = write_cdb_standard(&dir, Path::new("cl"), &["other.cpp"], p.standard);
    let second = format!("other={}", db.display());
    let added = ["--db", &second, "--allow-not-compiled=cl"];
    stops(root, p, mode, &[flags, &added].concat(), NOT_WHOLE);
}

/// As [`run_all`], of a run that publishes nothing. The result has the exit code,
/// the output and the errors.
fn run_nothing_published(
    root: &Path,
    p: &Program<'_>,
    mode: &str,
    flags: &[&str],
    compiler: &Path,
) -> (i32, String, String) {
    let (end, patch) = run_all(root, p, mode, flags, compiler);
    assert!(patch.is_empty(), "{}, {mode}: {patch}", p.name);
    end
}

/// Runs everything in `root` with `flags`, for a database of `compiler`. The result
/// has the exit code, the output and the errors, and the patch.
fn run_all(
    root: &Path,
    p: &Program<'_>,
    mode: &str,
    flags: &[&str],
    compiler: &Path,
) -> ((i32, String, String), String) {
    let src = root.join("src");
    let mut sources: Vec<_> = fs::read_dir(&src)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|file| is_source(file))
        .collect();
    sources.sort();
    let sources: Vec<_> = sources.iter().map(String::as_str).collect();
    let db = write_cdb_standard(&src, compiler, &sources, p.standard);
    let patch = root.join(format!("{mode}.patch"));
    let mut args = os(&["migrate", "run", "--from", "llvm::sys", "--to", "llvm::msys"]);
    // `flags` may have a second database, and then each needs a name.
    args.extend(os(&["--db", &format!("own={}", db.display())]));
    args.extend(os(flags));
    for (flag, path) in [
        ("--owned", &src),
        ("--store", &root.join(format!("{mode}-store"))),
        ("--patch", &patch),
        ("--declared", &root.join("declared")),
        ("--summary", &root.join(format!("{mode}.json"))),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    for (file, _) in p.files.iter().filter(|(file, _)| file.starts_with("../")) {
        args.extend(["--readonly".into(), src.join(file).into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    ((code, out, err), fs::read_to_string(&patch).unwrap_or_default())
}

#[test]
fn known_front_end_error_of_a_lambda_in_the_signature_of_a_member_template() {
    front_end_error("member_lambda", "no viable overloaded operator[]");
}

#[test]
fn known_front_end_error_of_a_defaulted_unequal() {
    front_end_error(
        "unequal_of_a_base",
        "cannot be compared because its 'operator!=' is implicitly deleted",
    );
}

const MARKED: &str = include_str!("derived_rows/marked_lookup_sets.txt");
const NOT_WHOLE: &str = "has an argument-dependent lookup that is not whole (not-searched;";

/// The two ways to run a program beside the one pass, with what each is called.
const FORMS: [(&str, &[&str]); 2] =
    [("ladders", &["--site-ladders"]), ("engine", &["--judged-control"])];

/// KNOWN LIMIT: a lookup that the front end marks as not whole stops the run
/// (`marked_lookup_sets.txt`), but for the one pass, see
/// [`a_lookup_that_is_not_whole_does_not_stop_the_files_beside_it`]. What the run
/// would publish without the mark is wrong for each `_other_` program. In a `_same_` twin
/// the destination has no function of that name. A run that sees every compile says so: the
/// twin keeps its name, and nothing stops. Where a command is left out it stops as well.
#[test]
fn known_limit_a_lookup_that_is_not_whole_stops_the_run() {
    let programs = programs(MARKED);
    assert_eq!(programs.len(), 16);
    for p in &programs {
        let root = test_root(&format!("wp802-marked-{}", p.name));
        write_files(&root, p, str::to_owned);
        assert_eq!(exit(&root, p, None), p.before, "{}", p.name);
        let moved = root.join("moved");
        write_files(&moved, p, |text| text.replace("llvm::sys", "llvm::msys"));
        let by_hand = if is_same(p) { p.before } else { Some(50) };
        assert_eq!(exit(&moved, p, None), by_hand, "{}", p.name);
        for (mode, flags) in FORMS {
            if is_same(p) {
                let compiler = oracle::oracle().as_command_word();
                let (code, out, err) = run_nothing_published(&root, p, mode, flags, compiler);
                assert_eq!(code, 0, "{}, {mode}: {out}\n{err}", p.name);
                assert!(!err.contains(NOT_WHOLE), "{}, {mode}: {err}", p.name);
            } else {
                stops(&root, p, mode, flags, NOT_WHOLE);
            }
            stops_with_a_command_left_out(&root, p, &format!("{mode}-left-out"), flags);
        }
    }
}

/// Four programs that the limit had too (`marked_untouched_place.txt`): the move does not
/// touch the place that was not searched. Verify refuses the reader and nothing is
/// published, as before the front end had the mark.
#[test]
fn a_marked_lookup_with_an_untouched_place_is_left_to_verify() {
    let _back_out = back_out::back_out();
    let programs = programs(include_str!("derived_rows/marked_untouched_place.txt"));
    assert_eq!(programs.len(), 4);
    let mut compilers = gccs_of("a marked lookup with an untouched place");
    compilers.push(clang());
    for p in &programs {
        let root = test_root(&format!("wp905-untouched-{}", p.name));
        write_files(&root, p, str::to_owned);
        assert_eq!(exit(&root, p, None), p.before, "{}", p.name);
        // The directive in the lambda brings the destination's `operator==`, by ordinary
        // lookup. The place that was not searched has no part in it.
        let moved = root.join("moved");
        write_files(&moved, p, |text| text.replace("llvm::sys", "llvm::msys"));
        let by_hand = if is_same(p) { p.before } else { Some(50) };
        assert_eq!(exit(&moved, p, None), by_hand, "{}", p.name);
        for compiler in &compilers {
            for (mode, flags) in [
                ("ladders", &["--site-ladders"][..]),
                ("records", &["--judged-control", "--records-only"]),
                ("engine", &["--judged-control"]),
            ] {
                let at = format!("{}, {mode}, {}", p.name, compiler.name);
                let mode = format!("{mode}-{}", compiler.name);
                let (_, out, err) = run_nothing_published(&root, p, &mode, flags, &compiler.path);
                assert!(!err.contains("lookup_unknown"), "{at}: {out}\n{err}");
                let summary = fs::read(root.join(format!("{mode}.json"))).unwrap();
                let summary = json::parse(&summary).unwrap();
                let refused = if flags.contains(&"--judged-control") {
                    err.lines().chain(out.lines()).any(|line| {
                        line.starts_with("first rejected ") && line.ends_with("finding: Changed")
                    })
                } else {
                    let frozen = rows(&summary, "frozen_observers");
                    frozen.len() == 1 && get_str(&frozen[0], "cause") == Some("verify_rejected")
                };
                assert!(refused, "{at}: {out}\n{err}");
            }
        }
    }
}

/// The one pass holds the file with the lookup alone: a file beside
/// it moves, and nothing of the program does.
#[test]
fn a_lookup_that_is_not_whole_does_not_stop_the_files_beside_it() {
    let programs = programs(MARKED);
    for p in programs.iter().filter(|p| p.name.starts_with("called_same_")) {
        let root = test_root(&format!("wp802-marked-beside-{}", p.name));
        write_files(&root, p, str::to_owned);
        let beside = "namespace llvm::sys { inline int other() { return 0; } }\n\
                      int use() { return llvm::sys::other(); }\n";
        fs::write(root.join("src/beside.cpp"), beside).unwrap();
        let compiler = oracle::oracle().as_command_word();
        let ((code, out, err), patch) = run_all(&root, p, "one-pass", &ONE_PASS, compiler);
        assert_eq!(code, 0, "{}: {out}\n{err}", p.name);
        let edits = patch.lines().filter(|line| line.starts_with(['+', '-']));
        let edits: Vec<_> = edits.filter(|line| !line.starts_with("--- ")).collect();
        let moved = beside.replace("llvm::sys", "llvm::msys");
        let mut expected = vec![format!("+++ {}", root.join("src/beside.cpp").display())];
        expected.extend(beside.lines().map(|line| format!("-{line}")));
        expected.extend(moved.lines().map(|line| format!("+{line}")));
        assert_eq!(edits, expected, "{}", p.name);
    }
}

const LAMBDA_DIRECTIVES: &str = include_str!("derived_rows/lambda_directives.txt");
const DEFAULTED_IN_TYPES: &str = include_str!("derived_rows/defaulted_in_types.txt");

/// The lambda finds the destination by a directive or a using-declaration.
#[test]
fn a_directive_in_a_lambda_in_a_type_rejects() {
    let _back_out = back_out::back_out();
    check_some("directives", LAMBDA_DIRECTIVES, |p| !is_same(p), kept);
}

fn is_same(p: &Program<'_>) -> bool {
    p.name.contains("_same_")
}

/// RIGHT PROGRAMS LOST. A dependency opens the destination already, so the
/// directive names another namespace after the move (`changed
/// <...>::<using_directive 0>`), though the program means the same. The loss
/// is WP-602's, and WP-613 is to cure it. A using-declaration's twin moves.
#[test]
fn known_lost_right_programs_with_a_directive_into_an_opened_namespace() {
    let _back_out = back_out::back_out();
    let of_a_directive = |p: &Program<'_>| kept(p) && p.why.ends_with("::<using_directive 0>");
    let declares = |p: &Program<'_>| p.name.starts_with("open_declaration_");
    check_some("lost-directives", LAMBDA_DIRECTIVES, is_same, |p| {
        if declares(p) { moved(p) } else { of_a_directive(p) }
    });
    check_some("lost-defaulted", DEFAULTED_IN_TYPES, is_same, of_a_directive);
}

/// The array bound beside the directive is a constant in one image only, so the
/// lambda's own row is incomplete and rejects nothing. The row of what the
/// directive names does.
#[test]
fn a_directive_beside_an_array_bound_in_a_lambda_in_a_type_rejects() {
    let _back_out = back_out::back_out();
    let fixture = include_str!("derived_rows/directives_beside_bounds.txt");
    check("bounds", fixture, |p| {
        let unpublished = |after: &After| matches!(after, After::Kept | After::Held);
        if p.name.contains("_same_") {
            return passed(p);
        }
        p.after.iter().all(unpublished)
    });
}

/// `digest/body-unheld` alone does not reject (`spec/digest.md` §2.2). The body
/// of a failed attempt is in no unit; other rows stop what it changes.
#[test]
fn a_lambda_that_decides_whether_a_substitution_fails_rejects() {
    let _back_out = back_out::back_out();
    let twins = |p: &Program<'_>| if p.name.contains("_same_") { passed(p) } else { kept(p) };
    check("failed", include_str!("derived_rows/failed_substitutions.txt"), twins);
    let fixture = include_str!("derived_rows/failed_substitutions_unnamed.txt");
    check("failed-unnamed", fixture, twins);
    let fixture = include_str!("derived_rows/failed_substitutions_in_templates.txt");
    check("failed-templates", fixture, twins);
}

/// The digest goes over declarations and expressions, not over extents.
#[test]
fn an_expression_without_an_extent_in_a_signature_rejects() {
    let _back_out = back_out::back_out();
    let fixture = include_str!("derived_rows/signature_extents.txt");
    check("extents", fixture, |p| if p.name.contains("_same_") { passed(p) } else { kept(p) });
}

/// What such a lambda declares: a comparison that is defaulted. The directive's
/// row comes first; `verify_wrong_images` has the row of the comparison's body.
#[test]
fn a_defaulted_comparison_in_a_lambda_in_a_type_rejects() {
    let _back_out = back_out::back_out();
    check_some("defaulted", DEFAULTED_IN_TYPES, |p| !is_same(p), kept);
}

/// The programs `_same_` of a fixture move, and nothing of them is
/// incomplete; the others stay.
fn check_complete(tag: &str, fixture: &str) {
    let same = |p: &Program<'_>| p.name.contains("_same_");
    check(tag, fixture, |p| if same(p) { moved(p) } else { kept(p) });
    let root = test_root(&format!("wp609-{tag}-causes"));
    for p in programs(fixture).iter().filter(|p| same(p)) {
        assert_eq!(causes(&root, p), Vec::<String>::new(), "{}", p.name);
    }
}

/// The constructor call that Kiln adds to an instantiated variable: the class
/// says what it does, and the call makes no unit incomplete.
#[test]
fn an_initialiser_added_on_use_is_compared_in_its_class() {
    let _back_out = back_out::back_out();
    check_complete("added", include_str!("derived_rows/added_initialisers.txt"));
}

/// What is left of a defaulted comparison that only an unevaluated operand
/// uses makes no unit incomplete either.
#[test]
fn a_dropped_body_of_a_comparison_makes_nothing_incomplete() {
    let _back_out = back_out::back_out();
    check_complete("dropped", include_str!("derived_rows/dropped_comparisons.txt"));
}

/// Published wrong by the site ladders before WP-609.
#[test]
fn programs_of_the_standard_library_keep_their_meaning_and_move() {
    let _back_out = back_out::back_out();
    check("library", include_str!("derived_rows/standard_library.txt"), passed);
}

#[test]
fn a_constraint_that_is_satisfied_as_before_does_not_reject() {
    let _back_out = back_out::back_out();
    check("lookup", include_str!("derived_rows/lookup_records.txt"), passed);
}

/// A program whose digest is not complete and equal where it is: published,
/// and not verified. Site ladders publish no such program, and it is verify
/// that stops the run, not the gate. When a cause is gone, its line has to go as well.
#[test]
fn a_unit_not_recorded_in_either_image_does_not_reject() {
    let _back_out = back_out::back_out();
    let fixture = include_str!("derived_rows/published_not_verified.txt");
    check("not-recorded", fixture, passed);
    let root = test_root("wp609-causes");
    for p in &programs(fixture) {
        assert!(!p.causes.is_empty(), "{}: no cause", p.name);
        assert_eq!(causes(&root, p), p.causes, "{}", p.name);
    }
}

/// These programs were in `published_not_verified.txt` until the front end kept the qualifier
/// (WP-923): the site ladders and the engine held them. Verify has no cause for them now.
#[test]
fn a_destructor_name_with_a_qualifier_is_verified() {
    let fixture = include_str!("derived_rows/destructor_names.txt");
    check("destructor-names", fixture, moved);
    let root = test_root("wp923-causes");
    for p in &programs(fixture) {
        assert_eq!(causes(&root, p), [] as [&str; 0], "{}", p.name);
    }
}

#[test]
fn an_order_unit_that_is_not_complete_does_not_reject() {
    let _back_out = back_out::back_out();
    let fixture = include_str!("derived_rows/order_unit.txt");
    check("order", fixture, passed);
    let root = test_root("wp609-order-causes");
    for p in programs(fixture).iter().filter(|p| p.name.starts_with("pragma_lib_")) {
        assert_eq!(causes(&root, p), p.causes, "{}", p.name);
    }
}

/// Known lost (WP-681): the `_same_` programs would mean the same after the
/// move, and one such header holds every file that includes it. The variable is
/// in no unit, for nothing the front end records says that the operand of a
/// `decltype` or `typeof` that declares it is not evaluated. When the front end
/// does, the `_same_` programs move and their causes go; the others stay
/// refused.
#[test]
fn known_lost_statement_expressions_in_types() {
    let _back_out = back_out::back_out();
    let fixture = include_str!("derived_rows/statement_expressions.txt");
    let same = |p: &Program<'_>| p.name.contains("_same_");
    check("statement", fixture, |p| if same(p) { held(p) } else { kept(p) });
    let root = test_root("wp611-statement-causes");
    for p in programs(fixture).iter().filter(|p| same(p) || p.name.starts_with("control_")) {
        assert_eq!(p.causes.is_empty(), !same(p), "{}", p.name);
        assert_eq!(causes(&root, p), p.causes, "{}", p.name);
    }
}

/// The value is equal by chance, and the image is refused all the same.
#[test]
fn a_call_that_resolves_to_another_function_rejects() {
    let _back_out = back_out::back_out();
    check("other-callee", include_str!("derived_rows/other_callee.txt"), kept);
}

/// What the rule costs: these programs would mean the same after the move.
#[test]
fn known_lost_moves() {
    let _back_out = back_out::back_out();
    check("lost-lookup", include_str!("derived_rows/lost_lookup_records.txt"), lost);
    check("lost-string", include_str!("derived_rows/lost_string_constant.txt"), lost);
    check("lost-recorded", include_str!("derived_rows/lost_recorded_part.txt"), lost);
}

/// A template that stays, and whose call finds a function that the destination
/// already had: refused whether an instantiation chooses that function or not.
#[test]
fn a_template_outside_that_finds_more_is_refused() {
    let _back_out = back_out::back_out();
    check("outside", include_str!("derived_rows/outside_same_name.txt"), kept);
}

/// The row of the lambda's directive rejects, which names a namespace that a
/// dependency has opened (WP-602), or the recorded part of the type that holds
/// the lambda, where the directive is outside it.
#[test]
fn a_directive_beside_a_defaulted_comparison_in_a_template_rejects() {
    let _back_out = back_out::back_out();
    check("comparisons", include_str!("derived_rows/comparisons_in_templates.txt"), kept);
}

/// The stated limit of `spec/verify.md` §8, "Stringised macro arguments read at
/// run time": all of the 24 programs print an argument with a name that moves,
/// and read the first character of the text while they run. They are published
/// in both modes, at their own standard. Verify lists each changed literal under
/// `strings` (the `//string` lines), and the comparison of the compiled programs
/// lists one text for each program (`spec/landed/migrate/WP-713.md` §4).
#[test]
fn a_printed_argument_read_at_run_time_is_published_stated_limit() {
    let strings = programs(include_str!("derived_rows/documented_strings.txt"));
    assert_eq!(strings.len(), 24);
    check_with("documented", &strings, changed);
}

/// Images that no row stops: the default argument of a second declaration with C
/// linkage is in no unit. Each would return 50 for 7. Verify does not accept the
/// reader, and nothing is published.
#[test]
fn a_default_argument_that_is_in_no_unit_is_not_published() {
    let _back_out = back_out::back_out();
    let fixture = programs(include_str!("derived_rows/c_linkage_defaults.txt"));
    check_with("c-linkage", &fixture, held);
}

/// The defaulted comparison of a class template would take another operator, and
/// the row of its body rejects. Site ladders and the engine run these at their
/// own standard too.
#[test]
fn a_defaulted_comparison_of_a_class_template_rejects() {
    let _back_out = back_out::back_out();
    let text = include_str!("derived_rows/comparisons_in_class_templates.txt");
    let fixture = programs(text);
    check_with("class-template", &fixture, kept);
}

/// Argument-dependent lookup alone finds the other function, so that no row but
/// the one of the operand unit rejects.
#[test]
fn an_operand_found_by_argument_dependent_lookup_rejects() {
    let _back_out = back_out::back_out();
    check("argument", include_str!("derived_rows/argument_lookup.txt"), |p| {
        if p.name.contains("_same_") { moved(p) } else { kept(p) }
    });
}
