//! WP-724, WP-726 (`spec/migrate.md` §2.2, §9). An owned opening that holds a
//! mover and a stayer is split round the stayer. If the cut is refused, the
//! opening keeps its old text, and so does each mover in it. Where another
//! opening of such a mover is written, the first image would be wrong whatever
//! it does elsewhere, so the mover stays before that image. These tests pin
//! what stays, for what reason, and what still moves.
//!
//! No published image here is wrong. The tests named `limit_*` are STATED
//! LIMITS and not wanted behaviour. What the search does with an image that is
//! judged all the same is in `refused_openings_judged`.
use super::built::{gcc, with_linker};
use super::wp630_known_base::both_gcc;
use super::wp636_stays::stays;
use super::wp820_holds::states;
use super::*;

pub(super) const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];
pub(super) const ORDINARY: &[&str] = &[];
pub(super) const LADDERS: &[&str] = &["--site-ladders", "--judge-rounds", "20"];
pub(super) const ENGINE: &[&str] = &["--judged-control", "--judge-rounds", "40"];
/// The engine with its first image alone: a stay would answer the rejection, and
/// no judgment is left for its plan (`budget_exhausted`).
pub(super) const FIRST: &[&str] = &["--judged-control", "--judge-rounds", "1"];
pub(super) const ASSUME: &str = "--placement-assumptions";

/// Read-only. It declares `Fn` and the primary `Info`, so a definition of `Fn`
/// and a specialization of `Info` stay. `number` needs the `Fn` of this
/// namespace to be complete. `tell` is defined for what moves too, and `put` has
/// other overloads in the sources.
pub(super) const DEP: &str = "#pragma once
namespace legacy {
class Fn;
template <class T = Fn> int number() { return T().n; }
template <class T> struct Info { static int id() { return 1; } };
template <class T> int tell(const T &t) { return t.bits; }
template <class T> bool same(const T &a, const T &b) { return a == b; }
inline int put(long) { return 2; }
}
#define WRAP(ty, ref) inline ty *unwrap(ref p) { return reinterpret_cast<ty *>(p); }
typedef struct Opaque *Ref;
";
pub(super) const FN: &str = "class Fn {\npublic:\n  int n = 2;\n};\n";
pub(super) const MASK: &str = "class Mask {\npublic:\n  int bits = 1;\n};\n";
/// `MASK` with its members defined elsewhere.
const MEMBERS_APART: &str =
    "class Mask {\npublic:\n  Mask(int);\n  int get() const;\n  int bits;\n};\n";
pub(super) const SPECIAL: &str =
    "template <> struct Info<Mask> { static int id() { return 2; } };\n";
/// `SPECIAL` as it is published.
const SPECIALIZED: &str =
    "template <> struct Info<::acme::Mask> { static int id() { return 2; } };\n";
/// Its friend declaration names a class that stays.
pub(super) const TIED: &str = "class Tied {\n  friend class Fn;\npublic:\n  int t = 1;\n};\n";
/// A table whose default for one macro expands another. Kiln records what the
/// table's text says about later inclusions as a hazard for any cut after it.
pub(super) const TABLE: &str = "#ifndef HANDLE_GLOBAL
#define HANDLE_GLOBAL(N) HANDLE_VALUE(N)
#endif
#ifndef HANDLE_VALUE
#define HANDLE_VALUE(N)
#endif
HANDLE_GLOBAL(Function)
#undef HANDLE_GLOBAL
#undef HANDLE_VALUE
";
const KIND: &str = "#pragma once
namespace legacy {
enum class Kind {
#define HANDLE_VALUE(Name) Name##Val,
#include \"table.def\"
};
}
";
/// One directive that declares a class that stays and one that moves.
const LIST: &str = "ITEM(Fn)\nITEM(Mask)\n#undef ITEM\n";
pub(super) const LISTED: &str = "#define ITEM(C) class C;\n#include \"list.def\"\n";

pub(super) type Files = Vec<(&'static str, String)>;

fn includes(after_table: bool) -> String {
    let table = if after_table { "#include \"kind.h\"\n" } else { "" };
    format!("#pragma once\n#include \"dep.h\"\n{table}")
}

/// The published `a.h`: its opening is split round `stays`, and what stood
/// before and after it is in the new namespace.
fn split(after_table: bool, [before, stays, after]: [&str; 3]) -> String {
    let (includes, stays) = (includes(after_table), stays.trim_end());
    format!(
        "{includes}namespace acme {{\n{before}}} namespace legacy {{ {stays} }} \
         namespace acme {{\n{after}}}\n"
    )
}

/// `a.h` holds `body` in one opening. `after_table` puts the table before it.
pub(super) fn header(body: &str, after_table: bool) -> Files {
    let includes = includes(after_table);
    let mut files = vec![("a.h", format!("{includes}namespace legacy {{\n{body}}}\n"))];
    if body.contains("list.def") {
        files.push(("list.def", LIST.into()));
    }
    if after_table {
        files.extend([("kind.h", KIND.into()), ("table.def", TABLE.into())]);
    }
    files
}

/// `Mask` is named from three other owned files. The program returns 3, and 2 of
/// it come from a definition that has to stay where the dependency looks for it.
/// What a macro writes has no value. There the text of `a.h` is the only check.
pub(super) fn used(body: &str, after_table: bool) -> Files {
    let mut files = header(body, after_table);
    let stays = if body.contains(FN) {
        "legacy::number()"
    } else if body.contains(SPECIAL) {
        "legacy::Info<legacy::Mask>::id()"
    } else {
        "2"
    };
    files.extend([
        (
            "b.h",
            "#pragma once\n#include \"a.h\"\nnamespace legacy {
inline int read(const Mask &m) { return m.bits; }\n}\nint outside(const legacy::Mask &m);\n"
                .into(),
        ),
        (
            "c.h",
            "#pragma once\nnamespace legacy {\nclass Mask;\nint size(const Mask &);\n}\n".into(),
        ),
        (
            "m.cpp",
            "#include \"b.h\"\n#include \"c.h\"
int outside(const legacy::Mask &m) { return m.bits; }
int legacy::size(const Mask &m) { return m.bits; }
int main() { legacy::Mask m; return legacy::read(m) * outside(m) * legacy::size(m) + STAYS; }\n"
                .replace("STAYS", stays),
        ),
    ]);
    files
}

/// The members of `Mask` are defined in an opening of `m.cpp`, which holds
/// nothing else. The program returns 3.
pub(super) fn defined_apart(body: &str, after_table: bool) -> Files {
    let mut files = header(&body.replace(MASK, MEMBERS_APART), after_table);
    files.push((
        "m.cpp",
        "#include \"a.h\"\nnamespace legacy {\nMask::Mask(int n) : bits(n) {}
int Mask::get() const { return bits; }\n}\nint main() { legacy::Mask m(3); return m.get(); }\n"
            .into(),
    ));
    files
}

pub(super) struct Ran {
    pub(super) root: case_scratch::Scratch,
    pub(super) summary: Value,
    /// The summary and the output of the run before it, if that one kept movers back.
    pub(super) listed: Option<(Value, String)>,
    pub(super) out: String,
}

impl Ran {
    /// The summary of the run in which the rule of WP-726 kept movers back.
    pub(super) fn keeping(&self) -> &Value {
        self.listed.as_ref().map_or(&self.summary, |listed| &listed.0)
    }

    /// What that run printed.
    pub(super) fn keeping_said(&self) -> &str {
        self.listed.as_ref().map_or(&self.out, |listed| &listed.1)
    }

    /// `name`'s text in the image with this digest, or None if it is unedited:
    /// an image may hold a file that has its old text.
    pub(super) fn text(&self, overlay: &str, name: &str) -> Option<String> {
        let store = Store::open(&self.root.join("store"), Access::Shared).unwrap();
        let id = Digest::from_hex(overlay).unwrap();
        let raw = store.read_object(Object::Overlay, &id).unwrap().unwrap();
        let overlay = Overlay::from_bytes(&raw).unwrap();
        let path = self.root.join("src").join(name);
        let file = overlay.files.iter().find(|f| f.path == path.as_os_str().as_bytes())?;
        let text = store.read_blob(&file.post.content).unwrap().unwrap();
        (text != fs::read(path).unwrap()).then(|| String::from_utf8(text).unwrap())
    }

    pub(super) fn stop(&self) -> &str {
        get_str(&self.summary, "stop_reason").unwrap()
    }

    /// The files that the published patch changes. The image has the same ones.
    pub(super) fn published(&self, files: &Files) -> Vec<&'static str> {
        let patch = fs::read_to_string(self.root.join("final.patch")).unwrap_or_default();
        let changed =
            |name: &&str| patch.lines().any(|line| line.strip_prefix("+++ ") == Some(*name));
        let mut names: Vec<_> = files.iter().map(|f| f.0).filter(changed).collect();
        names.sort_unstable();
        assert_eq!(names.is_empty(), patch.is_empty(), "{patch}");
        let overlay = get_str(&self.summary, "overlay");
        for (name, _) in files {
            let edited = overlay.is_some_and(|overlay| self.text(overlay, name).is_some());
            assert_eq!(edited, names.contains(name), "{name}: {patch}");
        }
        names
    }

    /// Each plan that was made again for an opening that is not written, as
    /// `file: units (reason)`, with `named` if the refusal names the unit and
    /// not all of its opening stays, and `+ units` for those tied to them.
    pub(super) fn kept(&self) -> Vec<String> {
        let rows = wp463_ladders::rows;
        let ladders = rows(self.keeping(), "rounds")[0].get("site_ladders").unwrap();
        let short = |v: &Value| get_str(v, "name").unwrap().replace("legacy::", "");
        let steps = rows(ladders, "unwritten_openings").iter().map(|step| {
            let units = rows(step, "units").iter().map(|unit| {
                let path = get_str(unit.get("opening").unwrap(), "path").unwrap();
                let file = path.rsplit('/').next().unwrap();
                let step = match get_str(unit, "step") {
                    Some("named_in_the_refusal") => ", named",
                    Some("whole_opening") => "",
                    other => panic!("{other:?}"),
                };
                format!("{file}: {} ({}{step})", short(unit), get_str(unit, "reason").unwrap())
            });
            let tied = rows(step, "followers").iter().map(|unit| format!("+ {}", short(unit)));
            let mut units: Vec<_> = units.collect();
            units.sort_unstable();
            let mut tied: Vec<_> = tied.collect();
            tied.sort_unstable();
            [units, tied].concat().join(", ")
        });
        steps.collect()
    }

    /// The first round's places of `class`: the file and the byte range in it.
    pub(super) fn places(&self, class: &str) -> Vec<(&str, std::ops::Range<usize>)> {
        let ladders = &wp463_ladders::rows(&self.summary, "rounds")[0];
        let ladders = ladders.get("site_ladders").unwrap();
        let places = wp463_ladders::rows(ladders, "sites").iter().filter(|site| {
            wp463_ladders::rows(site, "classes").contains(&Value::Str(class.into()))
        });
        let at = |site, end| usize::try_from(get_u64(site, end).unwrap()).unwrap();
        places
            .map(|site| {
                let name = get_str(site, "path").unwrap().rsplit('/').next().unwrap();
                (name, at(site, "lo")..at(site, "hi"))
            })
            .collect()
    }

    /// The openings of a file that keep their text because a stayer is in them.
    pub(super) fn refused(&self) -> Vec<&str> {
        self.places("stay_not_honoured").into_iter().map(|place| place.0).collect()
    }

    /// The engine's first image, after a run whose one judgment rejected it. That
    /// nothing was left to propose for it shows the stay of a run with more: only
    /// then does a unit stay.
    pub(super) fn only_image(&self) -> &str {
        let control = wp463_ladders::report(&self.summary).get("judged_control").unwrap();
        assert_eq!(get_str(control, "forward_stop"), Some("budget"));
        assert_eq!(get_u64(control, "judgments"), Some(1));
        get_str(control.get("control").unwrap(), "overlay").unwrap()
    }
}

fn is_source(name: &str) -> bool {
    Path::new(name).extension().is_some_and(|ext| ext == "cpp")
}

/// The sources and the dependency below `root`, and a run's command for them.
pub(super) fn command(
    root: &Path,
    files: &Files,
    standard: &str,
    options: &[&str],
) -> Vec<OsString> {
    let (src, dep) = (root.join("src"), root.join("dep"));
    fs::create_dir(&src).unwrap();
    fs::create_dir(&dep).unwrap();
    fs::write(dep.join("dep.h"), DEP).unwrap();
    for (name, text) in files {
        fs::write(src.join(name), text).unwrap();
    }
    let include = format!("-I{}", dep.display());
    let units: Vec<_> = files.iter().map(|f| f.0).filter(|name| is_source(name)).collect();
    let cdb = write_cdb_standard(&src, oracle::oracle().as_command_word(), &units, standard);
    let commands = fs::read_to_string(&cdb).unwrap();
    fs::write(&cdb, commands.replace("\"-c\"", &format!("\"{include}\", \"-c\""))).unwrap();
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    args.extend(os(&["--closed-world"]));
    args.extend(os(options));
    for (flag, path) in [
        ("--db", cdb),
        ("--owned", src.clone()),
        ("--readonly", dep),
        ("--store", root.join("store")),
        ("--summary", root.join("summary.json")),
        ("--patch", root.join("final.patch")),
        ("--relative-to", src),
    ] {
        args.extend([OsString::from(flag), path.into()]);
    }
    if options.contains(&"--judged-control") {
        args.extend(["--rounds-dir".into(), root.join("rounds").into()]);
    }
    args
}

/// One run. The program returns 3 before it, and after it if it publishes,
/// when Clang builds it and when each of `gcc` does.
///
/// A run of the judged control that keeps movers back for an opening publishes
/// nothing (WP-980). Then this is the run after it, with the lines it proposed.
pub(super) fn run(
    tag: &str,
    files: &Files,
    standard: &str,
    options: &[&str],
    gcc: &[oracle::Subject],
) -> Ran {
    let options_name = options.concat().replace('/', "-");
    let root = test_root(&format!("refused-opening-{tag}-{standard}{options_name}"));
    let mut args = command(&root, files, standard, options);
    let include = format!("-I{}", root.join("dep").display());
    let src = root.join("src");
    let summary = || json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    let (mut code, mut out, mut err) = run_slip_env(&args, Some("1"));
    let mut listed = None;
    if code == 1 && options.contains(&"--judged-control") {
        listed = Some((summary(), out.clone()));
        let steps = root.join("rounds/steps.proposed");
        assert!(steps.exists(), "{tag}: {out}\n{err}");
        args.extend(["--steps".into(), steps.into()]);
        (code, out, err) = run_slip_env(&args, Some("1"));
    }
    assert_eq!(code, 0, "{tag}: {out}\n{err}");
    let summary = summary();
    let ran = Ran { root, summary, listed, out };
    let image = ran.root.join("image");
    fs::create_dir(&image).unwrap();
    for (name, text) in files {
        let post = get_str(&ran.summary, "overlay").and_then(|overlay| ran.text(overlay, name));
        fs::write(image.join(name), post.as_ref().unwrap_or(text)).unwrap();
    }
    for dir in [&src, &image] {
        let compilers = std::iter::once(oracle::oracle().link()).chain(gcc.iter().map(with_linker));
        for mut compiler in compilers {
            let program = ran.root.join("prog");
            compiler.arg(format!("-std={standard}")).arg(&include).arg(dir.join("m.cpp"));
            let out = compiler.arg("-o").arg(&program).output().unwrap();
            assert!(out.status.success(), "{tag}: {}", String::from_utf8_lossy(&out.stderr));
            let code = proc::program(&program).status().unwrap().code();
            assert_eq!(code, Some(3), "{tag} {standard} {options:?}: {}", dir.display());
        }
    }
    ran
}

/// What a mode ends with: its stop reason and the files that it changes.
pub(super) type End = (&'static str, &'static [&'static str]);

/// Some opening cannot be cut at its stayer. The engine and the ladders make
/// `kept` stay, plan again and publish `changed` at the first judgment, or end
/// with the sources if nothing is left to move. The ordinary mode learns of the
/// refusal after its first round and keeps what its refusals name then. It ends
/// with `ordinary`.
pub(super) fn kept(
    tag: &str,
    files: &Files,
    extra: &[&str],
    kept: &[&str],
    changed: &[&str],
    ordinary: End,
) {
    let gcc = both_gcc();
    for standard in STANDARDS {
        for mode in [ENGINE, LADDERS] {
            let run = run(tag, files, standard, &[mode, extra].concat(), &gcc);
            assert_eq!(run.kept(), kept, "{tag} {standard} {mode:?}");
            assert_eq!(run.published(files), changed, "{tag} {standard} {mode:?}");
            let stop = if changed.is_empty() { "base_verified" } else { "refusal_free" };
            assert_eq!(run.stop(), stop, "{tag} {standard} {mode:?}");
            let report = wp463_ladders::report(&run.summary);
            if let Some(control) = report.get("judged_control") {
                assert_eq!(get_u64(control, "judgments"), Some(1), "{tag} {standard}");
                // Nothing was rejected, also if nothing is left to write.
                let end = if changed.is_empty() { "nothing to publish" } else { "published" };
                let line = format!("judged control: {end}, 1 judgment(s)\n");
                assert!(run.out.contains(&line), "{tag} {standard}: {}", run.out);
                assert!(!run.out.contains("first rejected"), "{tag} {standard}: {}", run.out);
            }
        }
        let plain = run(tag, files, standard, &[ORDINARY, extra].concat(), &gcc);
        assert_eq!((plain.stop(), &plain.published(files)[..]), ordinary, "{tag} {standard}");
    }
}

/// Every mode publishes these files, and `a` is the new text of `a.h`.
fn published(tag: &str, files: &Files, extra: &[&str], changed: &[&str], a: Option<&str>) {
    let gcc = gcc("the value of an image with a split opening");
    for standard in STANDARDS {
        for mode in [ENGINE, LADDERS, ORDINARY] {
            let run = run(tag, files, standard, &[mode, extra].concat(), gcc.as_slice());
            assert_eq!(run.stop(), "refusal_free", "{tag} {standard} {mode:?}");
            assert_eq!(run.published(files), changed, "{tag} {standard} {mode:?}");
            if mode != ORDINARY {
                assert_eq!(run.kept(), [""; 0], "{tag} {standard} {mode:?}");
            }
            let overlay = get_str(&run.summary, "overlay").unwrap();
            assert_eq!(run.text(overlay, "a.h").as_deref(), a, "{tag} {standard} {mode:?}");
        }
    }
}

/// `Mask` stays: the front end refuses the cut, or the planner has none.
const CUT: &str = "a.h: Mask (stay_not_honoured:placement:conditional_arm_changes_scope)";
const NONE: &str = "a.h: Mask (stay_not_honoured)";
pub(super) const ALL: [&str; 4] = ["a.h", "b.h", "c.h", "m.cpp"];

/// Nothing refuses the cut: the opening is split round a class that a
/// dependency declares, a specialization of its template, and a class that
/// befriends one that stays.
#[test]
fn an_opening_is_split_round_each_kind_of_stayer() {
    let a = |parts| split(false, parts);
    let (declared, special) = ([FN, MASK].concat(), [MASK, SPECIAL].concat());
    published("split-declared", &used(&declared, false), &[], &ALL, Some(&a(["", FN, MASK])));
    published(
        "split-special",
        &used(&special, false),
        &[],
        &ALL,
        Some(&a([MASK, SPECIALIZED, ""])),
    );
    let tied = [TIED, FN].concat();
    let files = used(&[&tied, MASK].concat(), false);
    published("split-friend", &files, &[], &ALL, Some(&a(["", &tied, MASK])));
}

/// The table before the opening makes Kiln refuse the cut
/// (`conditional_arm_changes_scope`). `Mask` would then have no definition in
/// `acme`, where `c.h` declares it.
#[test]
fn the_movers_of_a_cut_refused_after_a_table_stay() {
    let end: End = ("refusal_free", &["kind.h"]);
    let rest = ["b.h", "kind.h", "m.cpp"];
    kept("declared", &used(&[FN, MASK].concat(), true), &[], &[CUT], &rest, end);
    kept("special", &used(&[MASK, SPECIAL].concat(), true), &[], &[CUT], &rest, end);
    kept("friend", &used(&[TIED, FN, MASK].concat(), true), &[], &[CUT], &rest, end);
}

/// The same table and an opening whose stayer is what a macro wrote. It lies
/// in no part of the opening that can be left out of the move.
#[test]
fn the_movers_beside_a_stayer_written_by_a_macro_stay() {
    let files = used(&[MASK, "WRAP(Fn, Ref)\n"].concat(), true);
    let end = ("refusal_free", &["kind.h"][..]);
    kept("macro", &files, &[], &[NONE], &["b.h", "kind.h", "m.cpp"], end);
}

/// With the hazards assumed away the same openings are cut and all move.
#[test]
fn the_placement_assumptions_allow_the_cut_after_a_table() {
    let all = ["a.h", "b.h", "c.h", "kind.h", "m.cpp"];
    let a = |parts| split(true, parts);
    let wrap = "WRAP(Fn, Ref)\n";
    for (tag, body, a) in [
        ("assumed-declared", [FN, MASK], a(["", FN, MASK])),
        ("assumed-special", [MASK, SPECIAL], a([MASK, SPECIALIZED, ""])),
        ("assumed-macro", [MASK, wrap], a([MASK, wrap, ""])),
    ] {
        published(tag, &used(&body.concat(), true), &[ASSUME], &all, Some(&a));
    }
}

/// One directive in the opening writes a declaration that stays and one that
/// moves. No cut can part them, with or without the assumptions.
#[test]
fn the_movers_of_a_directive_that_also_writes_a_stayer_stay() {
    let files = used(&[LISTED, FN, MASK].concat(), false);
    for (tag, extra) in [("directive", &[][..]), ("directive-assumed", &[ASSUME])] {
        kept(tag, &files, extra, &[NONE], &["b.h", "c.h", "m.cpp"], ("refusal_free", &[]));
    }
}

/// No declaration but a friend's names `Ghost`, so one text writes the class
/// that stays and the name. `Ghost` stays with its class, as it does with a
/// declaration of its own, and the opening is split after them.
#[test]
fn a_class_that_only_a_friend_declaration_names_stays_with_its_class() {
    let tied = TIED.replace("  friend", "  friend class Ghost;\n  friend");
    let only = [&tied, FN].concat();
    let declared = ["class Ghost;\n", &only].concat();
    for (tag, stays, extra) in [
        ("friend-only", &only, &[][..]),
        ("friend-only-assumed", &only, &[ASSUME]),
        ("friend-declared", &declared, &[]),
    ] {
        let files = used(&[stays, MASK].concat(), false);
        published(tag, &files, extra, &ALL, Some(&split(false, ["", stays, MASK])));
    }
    let alone = defined_apart(&[&only, MASK].concat(), false);
    let a = split(false, ["", &only, MASK]).replace(MASK, MEMBERS_APART);
    published("friend-alone", &alone, &[], &["a.h", "m.cpp"], Some(&a));
}

/// The opening of `m.cpp` holds no stayer, but no spelling defines the members
/// of a class from another namespace. It keeps its text with the class.
#[test]
fn the_members_of_a_class_in_a_refused_opening_stay_with_it() {
    let after_table = defined_apart(&[FN, MASK].concat(), true);
    let end = ("refusal_free", &["kind.h"][..]);
    kept("members", &after_table, &[], &[CUT], &["kind.h"], end);
    let listed = defined_apart(&[LISTED, FN, MASK].concat(), false);
    kept("members-directive", &listed, &[ASSUME], &[NONE], &[], ("refusal_free", &[]));
    // The refused opening declares `Kind` once more, which `kind.h` defines, so
    // that stays too.
    let again = defined_apart(&[FN, "enum class Kind;\n", MASK].concat(), true);
    let both = ["Kind", "Mask"].map(|name| CUT.replace("Mask", name)).join(", ");
    kept("members-again", &again, &[], &[&both], &[], ("refusal_free", &[]));
}

/// A stay makes the next opening one that needs a cut: `b.h` declares `Mask`
/// beside `Second`, `c.h` declares `Second` beside `Third`, `d.h` declares
/// `Third` beside `Fourth`. A plan is made for each. Nothing else declares
/// `Fourth`, so all its uses keep the old name with it, and it needs no plan.
#[test]
fn a_mover_that_stays_can_cost_the_next_opening_its_cut() {
    let mut files = header(&[FN, MASK].concat(), true);
    let next = |of: &str, name: &str, value: u8| {
        format!(
            "#pragma once\n#include \"kind.h\"\nnamespace legacy {{
class {of};\nclass {name} {{ public: int v = {value}; }};\n}}\n"
        )
    };
    files.extend([
        ("b.h", next("Mask", "Second", 1)),
        ("c.h", next("Second", "Third", 1)),
        ("d.h", next("Third", "Fourth", 0)),
        (
            "m.cpp",
            "#include \"a.h\"\n#include \"b.h\"\n#include \"c.h\"\n#include \"d.h\"
int main() { legacy::Mask m; legacy::Second s; legacy::Third t; legacy::Fourth f;
  return m.bits + s.v + t.v + f.v; }\n"
                .into(),
        ),
    ]);
    let steps =
        [CUT, &CUT.replace("a.h: Mask", "b.h: Second"), &CUT.replace("a.h: Mask", "c.h: Third")];
    kept("chain", &files, &[], &steps, &["kind.h"], ("max_rounds", &[]));
    // WP-820 §3: only the third plan is judged, so the three holds share its state.
    for standard in STANDARDS {
        let run = run("chain-holds", &files, standard, ENGINE, &[]);
        let want = [2, 3, 4].map(|plan| (plan, vec![(4, "cleared")]));
        assert_eq!(states(run.keeping()), want, "{standard}");
    }
}

/// `Second` befriends `Mask` and `Third` befriends `Second`, so both stay with
/// it. The report has them as tied, each with what it is tied to, and only
/// `Mask` with the reason of an opening.
#[test]
fn what_is_tied_to_a_mover_that_stays_is_counted_apart() {
    let mut files = used(&[FN, MASK].concat(), true);
    let tied = |of: &str, name: &str| {
        format!("class {name} {{\n  friend class {of};\npublic:\n  int v = 0;\n}};\n")
    };
    files.push((
        "d.h",
        format!(
            "#pragma once\nnamespace legacy {{\n{}{}class Free {{}};\n}}\n",
            tied("Mask", "Second"),
            tied("Second", "Third")
        ),
    ));
    let main = files.iter_mut().find(|f| f.0 == "m.cpp").unwrap();
    main.1.insert_str(0, "#include \"d.h\"\n");
    main.1.push_str("legacy::Free free_; legacy::Third third;\n");
    for standard in STANDARDS {
        for mode in [ENGINE, LADDERS] {
            let run = run("tied", &files, standard, mode, &[]);
            assert_eq!(run.kept(), [format!("{CUT}, + Second, + Third")], "{standard} {mode:?}");
            let census = run.keeping().get("stayer_census").unwrap();
            let rows = wp463_ladders::rows(census, "rows");
            let row = |name: &str| rows.iter().find(|r| get_str(r, "name") == Some(name)).unwrap();
            let mask = row("legacy::Mask");
            let cause =
                "unwritten_opening:stay_not_honoured:placement:conditional_arm_changes_scope";
            // WP-820 §4: the judged control says which hold keeps each of them.
            let held = format!("hold:{cause}");
            let (cause, tie) =
                if mode == ENGINE { (&*held, Some("hold:tie:other")) } else { (cause, None) };
            assert_eq!(get_str(mask, "cause"), Some(cause), "{standard} {mode:?}");
            assert!(mask.get("follows").is_none(), "{standard} {mode:?}");
            for (name, of) in
                [("legacy::Second", "legacy::Mask"), ("legacy::Third", "legacy::Second")]
            {
                assert_eq!(get_str(row(name), "follows"), get_str(row(of), "key"), "{name}");
                assert_eq!(get_str(row(name), "cause"), tie, "{name}");
            }
            assert_eq!(get_u64(census, "followers"), Some(2), "{standard} {mode:?}");
            let by_cause = census.get("pinned_by_class").unwrap();
            assert_eq!(get_u64(by_cause, cause), Some(1), "{standard} {mode:?}");
            let line =
                ": 1 mover(s) stay, stay_not_honoured:placement:conditional_arm_changes_scope";
            assert!(run.keeping_said().contains(line), "{}", run.keeping_said());
            assert!(
                run.keeping_said().contains("with them 2 unit(s) stay that are tied to one"),
                "{}",
                run.keeping_said()
            );
            assert_eq!(
                run.published(&files),
                ["b.h", "d.h", "kind.h", "m.cpp"],
                "{standard} {mode:?}"
            );
        }
    }
}

/// The refused opening of `Mask` is its only one, so every use keeps the old
/// name and no new plan is made. `Second` and `Third` would stay with `Mask` in
/// that plan. They move.
#[test]
fn a_mover_with_no_written_opening_holds_back_nothing_tied_to_it() {
    let mut files = header(&[FN, MASK].concat(), true);
    let tied = |of: &str, name: &str| {
        format!(
            "#pragma once\nnamespace legacy {{\nclass {name} {{\n  friend class {of};\npublic:\n  \
             int v = 1;\n}};\n}}\n"
        )
    };
    let main = "#include \"a.h\"\n#include \"b.h\"\n#include \"c.h\"\nint main() { \
                return legacy::Mask().bits + legacy::Second().v + legacy::Third().v; }\n";
    files.extend([
        ("b.h", tied("Mask", "Second")),
        ("c.h", tied("Second", "Third")),
        ("m.cpp", main.into()),
    ]);
    let rest: &[&str] = &["b.h", "c.h", "kind.h", "m.cpp"];
    kept("tied-apart", &files, &[], &[], rest, ("refusal_free", &["kind.h"]));
}

/// `Mask` stays while another owned file names it in a template of the
/// dependency: the function that the template defines for it is unchanged.
#[test]
fn a_mover_that_stays_is_still_found_by_a_read_only_template() {
    let mut files = used(&[FN, MASK].concat(), true);
    let b = files.iter_mut().find(|f| f.0 == "b.h").unwrap();
    b.1 = b.1.replace("return m.bits;", "return tell(m) * Info<Mask>::id();");
    let rest = ["b.h", "kind.h", "m.cpp"];
    kept("instance", &files, &[], &[CUT], &rest, ("refusal_free", &["kind.h"]));
}

/// Two openings of one file. The first declares `Mask` and can be written, the
/// second defines it and cannot. What the first defines still moves.
#[test]
fn only_the_opening_that_cannot_be_cut_keeps_its_movers() {
    let mut files = header(&[FN, MASK].concat(), true);
    files[0].1 = files[0].1.replace(
        "#include \"kind.h\"",
        "namespace legacy {\nclass Mask;\nclass Early { public: int e = 2; };\n}\n#include \"kind.h\"",
    );
    let main = "#include \"a.h\"\nint main() { return legacy::Mask().bits + legacy::Early().e; }\n";
    files.push(("m.cpp", main.into()));
    let rest: &[&str] = &["a.h", "kind.h", "m.cpp"];
    kept("two", &files, &[], &[CUT], rest, ("refusal_free", rest));
}

/// STATED LIMIT. One macro invocation writes both openings of `f`, and only
/// the one that its argument names can be written. The table of the openings
/// has one row for the two, so no plan is made for it. The judgment finds the
/// split, and `f` stays after it.
#[test]
fn limit_two_openings_in_one_invocation_are_left_to_the_judgment() {
    let _back_out = back_out::back_out();
    let main = "#define OPEN namespace legacy
#define BOTH(M) OPEN { int f(); } namespace M { int f() { return 3; } }
BOTH(legacy)
namespace legacy { inline int other() { return 0; } }
int main() { return legacy::f() + legacy::other(); }\n";
    let files: Files = vec![("m.cpp", main.into())];
    let gcc = gcc("a program whose macro writes two openings");
    for standard in STANDARDS {
        for mode in [ENGINE, LADDERS] {
            let run = run("one-invocation", &files, standard, mode, gcc.as_slice());
            assert_eq!(run.kept(), [""; 0], "{standard} {mode:?}");
            assert_eq!(run.stop(), "refusal_free", "{standard} {mode:?}");
            assert_eq!(run.published(&files), ["m.cpp"], "{standard} {mode:?}");
            let image = fs::read_to_string(run.root.join("image/m.cpp")).unwrap();
            assert!(image.contains("BOTH(legacy)\nnamespace acme { inline int other"), "{image}");
        }
        let plain = run("one-invocation", &files, standard, ORDINARY, gcc.as_slice());
        assert_eq!((plain.stop(), &plain.published(&files)[..]), ("refusal_free", &["m.cpp"][..]));
    }
}

/// With more than one pass the rule is off, and the run says so. The image is
/// judged with `Mask` divided, and the run ends as it would without the rule:
/// nothing is published. One pass publishes the program.
#[test]
fn with_more_passes_the_rule_is_off_and_the_run_says_so() {
    let _back_out = back_out::back_out();
    let files = used(&[FN, MASK].concat(), true);
    let line = "openings that are not written keep no mover back: --passes is above 1\n";
    let gcc = gcc("the value of an image after one pass");
    for standard in STANDARDS {
        for mode in [ENGINE, LADDERS] {
            let two = [mode, &["--passes", "2"]].concat();
            let two = run("passes", &files, standard, &two, &[]);
            assert_eq!(two.out.matches(line).count(), 1, "{standard}: {}", two.out);
            let report = wp463_ladders::report(&two.summary);
            assert_eq!(report.get("unwritten_openings"), Some(&Value::Null), "{standard}");
            assert_eq!(two.stop(), "base_verified", "{standard} {mode:?}");
            assert_eq!(two.published(&files), [""; 0], "{standard} {mode:?}");
            let one = [mode, &["--passes", "1"]].concat();
            let one = run("pass", &files, standard, &one, gcc.as_slice());
            assert!(!one.out.contains(line), "{standard}: {}", one.out);
            assert_eq!(one.kept(), [CUT], "{standard}");
            assert_eq!(one.published(&files), ["b.h", "kind.h", "m.cpp"], "{standard}");
        }
    }
}

/// The one stay with which the engine answers the rejection of its first image:
/// the units, the reason, and the files that the run changes after it.
struct Stay {
    units: &'static [&'static str],
    why: &'static str,
    changes: &'static [&'static str],
}

impl Stay {
    /// `engine` made this stay alone. It publishes the rest, or nothing.
    fn ends(&self, engine: &Ran, files: &Files, what: &str) {
        let kept = stays(&engine.summary);
        let [(units, why, _)] = &kept[..] else { panic!("{what}: {kept:?}") };
        let mut units = units.clone();
        units.sort_unstable();
        assert_eq!((&units[..], *why), (self.units, self.why), "{what}");
        assert_eq!(engine.published(files), self.changes, "{what}");
        let stop = if self.changes.is_empty() { "base_verified" } else { "refusal_free" };
        assert_eq!(engine.stop(), stop, "{what}");
    }
}

/// A macro's argument names a class that stays: at namespace scope, where it
/// needs a qualifier after the move, and in a member of a class derived from
/// it, where it needs none. One text could serve both, `::legacy::Fn`, and the
/// readings are refused for being unequal (`uses_disagree`). The first image
/// then has the old argument in the new namespace, where nothing declares `Fn`.
/// The engine lets `User` stay, the only mover. Written out, `get` moves.
#[test]
fn limit_a_macro_argument_read_in_two_scopes_ends_the_search() {
    let _back_out = back_out::back_out();
    let files = |get: &str| -> Files {
        let a = "#pragma once\n#include \"dep.h\"\n#define GET(C, V) \\
  inline V *C::get() { V *p = this; return p; }
namespace legacy {\nclass Fn {\npublic:\n  int n = 3;\n};\n}\n";
        let u = format!(
            "#pragma once\n#include \"a.h\"\nnamespace legacy {{
class User : public Fn {{\npublic:\n  Fn *get();\n}};\n{get}\n}}\n"
        );
        let main = "#include \"u.h\"\nint main() { legacy::User u; return u.get()->n; }\n";
        vec![("a.h", a.into()), ("u.h", u), ("m.cpp", main.into())]
    };
    let written = files("inline Fn *User::get() { Fn *p = this; return p; }");
    published("argument-written", &written, &[], &["m.cpp", "u.h"], None);
    let files = files("GET(User, Fn)");
    let old = &files[1].1;
    let argument = old.find("Fn)").unwrap();
    let first = old
        .replace("namespace legacy", "namespace acme")
        .replace("public Fn", "public ::legacy::Fn");
    let gcc = both_gcc();
    let user = Stay { units: &["legacy::User"], why: "diagnostic", changes: &[] };
    for standard in STANDARDS {
        for (mode, stop) in [
            (FIRST, "budget_exhausted"),
            (ENGINE, "base_verified"),
            (LADDERS, "base_verified"),
            (ORDINARY, "refusal_free"),
        ] {
            let run = run("argument", &files, standard, mode, &gcc);
            assert_eq!(run.stop(), stop, "{standard} {mode:?}");
            assert_eq!(run.published(&files), [""; 0], "{standard} {mode:?}");
            if mode == FIRST {
                let place = ("u.h", argument..argument + 2);
                assert_eq!(run.places("uses_disagree"), [place], "{standard}");
                let image = run.text(run.only_image(), "u.h");
                assert_eq!(image.as_ref(), Some(&first), "{standard}");
            } else if mode == ENGINE {
                user.ends(&run, &files, standard);
            } else if mode == ORDINARY {
                let round = &wp463_ladders::rows(&run.summary, "rounds")[0];
                let refused = round.get("sites_by_reason").unwrap();
                assert_eq!(get_u64(refused, "uses_disagree"), Some(1), "{standard}");
            }
        }
    }
}
