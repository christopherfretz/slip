//! WP-724 (`spec/migrate.md` §2.2, §9). An owned opening that holds a mover and
//! a stayer is split round the stayer. If the cut is refused, the opening keeps
//! its old text, and so does each mover in it. Every other file still names
//! those movers in the new namespace, so the first image is wrong whatever it
//! does elsewhere. These tests pin what each mode does then.
//!
//! No published image here is wrong. The modes that publish nothing, or less
//! than they could, are STATED LIMITS and not wanted behaviour.
use super::built::{gccs, with_linker};
use super::*;

/// The oldest and the newest standard in use: no program here has a form that a
/// later standard adds, and none ended differently at C++20.
const STANDARDS: [&str; 2] = ["c++17", "c++23"];
const ORDINARY: &[&str] = &[];
const LADDERS: &[&str] = &["--site-ladders", "--judge-rounds", "20"];
const ENGINE: &[&str] = &["--judged-control", "--judge-rounds", "40"];
const ASSUME: &str = "--placement-assumptions";

/// Read-only. It declares `Fn` and the primary `Info`, so a definition of `Fn`
/// and a specialization of `Info` stay. `number` needs the `Fn` of this
/// namespace to be complete.
const DEP: &str = "#pragma once
namespace legacy {
class Fn;
template <class T = Fn> int number() { return T().n; }
template <class T> struct Info { static int id() { return 1; } };
}
#define WRAP(ty, ref) inline ty *unwrap(ref p) { return reinterpret_cast<ty *>(p); }
typedef struct Opaque *Ref;
";
const FN: &str = "class Fn {\npublic:\n  int n = 2;\n};\n";
const MASK: &str = "class Mask {\npublic:\n  int bits = 1;\n};\n";
const SPECIAL: &str = "template <> struct Info<Mask> { static int id() { return 2; } };\n";
/// `SPECIAL` as it is published.
const SPECIALIZED: &str =
    "template <> struct Info<::acme::Mask> { static int id() { return 2; } };\n";
/// Its friend declaration names a class that stays.
const TIED: &str = "class Tied {\n  friend class Fn;\npublic:\n  int t = 1;\n};\n";
/// A table whose default for one macro expands another. Kiln records what the
/// table's text says about later inclusions as a hazard for any cut after it.
const TABLE: &str = "#ifndef HANDLE_GLOBAL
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
const LISTED: &str = "#define ITEM(C) class C;\n#include \"list.def\"\n";

type Files = Vec<(&'static str, String)>;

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
fn header(body: &str, after_table: bool) -> Files {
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
fn used(body: &str, after_table: bool) -> Files {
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
fn defined_apart(body: &str, after_table: bool) -> Files {
    let mask = "class Mask {\npublic:\n  Mask(int);\n  int get() const;\n  int bits;\n};\n";
    let mut files = header(&body.replace(MASK, mask), after_table);
    files.push((
        "m.cpp",
        "#include \"a.h\"\nnamespace legacy {\nMask::Mask(int n) : bits(n) {}
int Mask::get() const { return bits; }\n}\nint main() { legacy::Mask m(3); return m.get(); }\n"
            .into(),
    ));
    files
}

struct Ran {
    root: case_scratch::Scratch,
    summary: Value,
}

impl Ran {
    /// `name`'s text in the image with this digest, or None if it is unedited:
    /// an image may hold a file that has its old text.
    fn text(&self, overlay: &str, name: &str) -> Option<String> {
        let store = Store::open(&self.root.join("store"), Access::Shared).unwrap();
        let id = Digest::from_hex(overlay).unwrap();
        let raw = store.read_object(Object::Overlay, &id).unwrap().unwrap();
        let overlay = Overlay::from_bytes(&raw).unwrap();
        let path = self.root.join("src").join(name);
        let file = overlay.files.iter().find(|f| f.path == path.as_os_str().as_bytes())?;
        let text = store.read_blob(&file.post.content).unwrap().unwrap();
        (text != fs::read(path).unwrap()).then(|| String::from_utf8(text).unwrap())
    }

    fn stop(&self) -> &str {
        get_str(&self.summary, "stop_reason").unwrap()
    }

    /// The files that the published image changes.
    fn published(&self, files: &Files) -> Vec<&'static str> {
        let Some(overlay) = get_str(&self.summary, "overlay") else { return Vec::new() };
        let mut names: Vec<_> =
            files.iter().map(|f| f.0).filter(|name| self.text(overlay, name).is_some()).collect();
        names.sort_unstable();
        names
    }

    /// The first round's places of `class`: the file and the byte range in it.
    fn places(&self, class: &str) -> Vec<(&str, std::ops::Range<usize>)> {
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
    fn refused(&self) -> Vec<&str> {
        self.places("stay_not_honoured").into_iter().map(|place| place.0).collect()
    }

    /// The engine's first image, after a run whose one judgment rejected it and
    /// left nothing to propose.
    fn only_image(&self) -> &str {
        let control = wp463_ladders::report(&self.summary).get("judged_control").unwrap();
        assert_eq!(get_str(control, "forward_stop"), Some("nothing_to_propose"));
        assert_eq!(get_u64(control, "judgments"), Some(1));
        get_str(control.get("control").unwrap(), "overlay").unwrap()
    }
}

/// One run. The program returns 3 before it, and after it if it publishes,
/// when Clang builds it and when GCC does.
fn run(
    tag: &str,
    files: &Files,
    standard: &str,
    options: &[&str],
    gcc_compilers: &[oracle::Subject],
) -> Ran {
    let root = test_root(&format!("refused-opening-{tag}-{standard}{}", options.concat()));
    let (src, dep) = (root.join("src"), root.join("dep"));
    fs::create_dir(&src).unwrap();
    fs::create_dir(&dep).unwrap();
    fs::write(dep.join("dep.h"), DEP).unwrap();
    for (name, text) in files {
        fs::write(src.join(name), text).unwrap();
    }
    let include = format!("-I{}", dep.display());
    let cdb = write_cdb_standard(&src, oracle::oracle().as_command_word(), &["m.cpp"], standard);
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
    ] {
        args.extend([OsString::from(flag), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{tag}: {out}\n{err}");
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    let ran = Ran { root, summary };
    let image = ran.root.join("image");
    fs::create_dir(&image).unwrap();
    for (name, text) in files {
        let post = get_str(&ran.summary, "overlay").and_then(|overlay| ran.text(overlay, name));
        fs::write(image.join(name), post.as_ref().unwrap_or(text)).unwrap();
    }
    for dir in [&src, &image] {
        let compilers =
            std::iter::once(oracle::oracle().link()).chain(gcc_compilers.iter().map(with_linker));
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
type End = (&'static str, &'static [&'static str]);

/// `a.h` cannot be cut at its stayer. The engine's one image leaves `a.h` as
/// it is and has `names` in `file`, is rejected, and nothing is left to try.
/// The ladders end with the sources. The ordinary mode keeps every mover of
/// `a.h` in its second round and publishes `ordinary`, if there is anything.
fn refused(tag: &str, files: &Files, extra: &[&str], [file, names]: [&str; 2], ordinary: End) {
    let gcc_compilers = gccs("the value of an image beside a refused opening");
    for standard in STANDARDS {
        let options = |mode: &[&'static str]| [mode, extra].concat();
        let engine = run(tag, files, standard, &options(ENGINE), &gcc_compilers);
        assert_eq!(engine.stop(), "rejected", "{tag} {standard}");
        assert_eq!(engine.published(files), [""; 0], "{tag} {standard}");
        assert_eq!(engine.refused(), ["a.h"], "{tag} {standard}");
        let first = engine.only_image();
        assert_eq!(engine.text(first, "a.h"), None, "{tag} {standard}");
        let text = engine.text(first, file).unwrap();
        assert!(text.contains(names), "{tag} {standard}: {text}");

        let ladders = run(tag, files, standard, &options(LADDERS), &gcc_compilers);
        assert_eq!(ladders.stop(), "base_verified", "{tag} {standard}");
        assert_eq!(ladders.published(files), [""; 0], "{tag} {standard}");

        let plain = run(tag, files, standard, &options(ORDINARY), &gcc_compilers);
        assert_eq!((plain.stop(), &plain.published(files)[..]), ordinary, "{tag} {standard}");
    }
}

/// Every mode publishes these files, and `a` is the new text of `a.h`.
fn published(tag: &str, files: &Files, extra: &[&str], changed: &[&str], a: Option<&str>) {
    let gcc_compilers = gccs("the value of an image with a split opening");
    for standard in STANDARDS {
        for mode in [ENGINE, LADDERS, ORDINARY] {
            let run = run(tag, files, standard, &[mode, extra].concat(), &gcc_compilers);
            assert_eq!(run.stop(), "refusal_free", "{tag} {standard} {mode:?}");
            assert_eq!(run.published(files), changed, "{tag} {standard} {mode:?}");
            let overlay = get_str(&run.summary, "overlay").unwrap();
            assert_eq!(run.text(overlay, "a.h").as_deref(), a, "{tag} {standard} {mode:?}");
        }
    }
}

const NAMED: [&str; 2] = ["m.cpp", "int outside(const acme::Mask &m)"];
const ALL: [&str; 4] = ["a.h", "b.h", "c.h", "m.cpp"];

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
/// (`conditional_arm_changes_scope`). `Mask` then has no definition in `acme`.
#[test]
fn limit_a_cut_refused_after_a_table_ends_the_search() {
    let only: End = ("refusal_free", &["kind.h"]);
    refused("declared", &used(&[FN, MASK].concat(), true), &[], NAMED, only);
    refused("special", &used(&[MASK, SPECIAL].concat(), true), &[], NAMED, only);
    refused("friend", &used(&[TIED, FN, MASK].concat(), true), &[], NAMED, only);
}

/// The same table and an opening whose stayer is what a macro wrote. It lies
/// in no part of the opening that can be left out of the move.
#[test]
fn limit_a_stayer_written_by_a_macro_after_a_table_ends_the_search() {
    let files = used(&[MASK, "WRAP(Fn, Ref)\n"].concat(), true);
    refused("macro", &files, &[], NAMED, ("refusal_free", &["kind.h"]));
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
fn limit_a_directive_with_a_mover_and_a_stayer_ends_the_search() {
    let files = used(&[LISTED, FN, MASK].concat(), false);
    for (tag, extra) in [("directive", &[][..]), ("directive-assumed", &[ASSUME])] {
        refused(tag, &files, extra, NAMED, ("refusal_free", &[]));
    }
}

/// No declaration but a friend's names `Ghost`. Its class stays and `Ghost`
/// moves, although one text writes both, so no cut can part them. With a
/// declaration of its own `Ghost` stays too, and the opening is split.
#[test]
fn limit_a_class_that_only_a_friend_declaration_names_ends_the_search() {
    let tied = TIED.replace("  friend", "  friend class Ghost;\n  friend");
    let files = used(&[&tied, FN, MASK].concat(), false);
    for (tag, extra) in [("friend-only", &[][..]), ("friend-only-assumed", &[ASSUME])] {
        refused(tag, &files, extra, NAMED, ("refusal_free", &[]));
    }
    let stays = ["class Ghost;\n", &tied, FN].concat();
    let declared = used(&[&stays, MASK].concat(), false);
    let a = split(false, ["", &stays, MASK]);
    published("friend-declared", &declared, &[], &ALL, Some(&a));
}

/// The opening of `m.cpp` holds no stayer and is renamed, while the class whose
/// members it defines keeps its place. No spelling defines them from there.
#[test]
fn limit_the_members_of_a_class_in_a_refused_opening_are_written_in_the_new_namespace() {
    let names = ["m.cpp", "namespace acme {\nlegacy::Mask::Mask(int n)"];
    let after_table = defined_apart(&[FN, MASK].concat(), true);
    refused("members", &after_table, &[], names, ("refusal_free", &["kind.h"]));
    let listed = defined_apart(&[LISTED, FN, MASK].concat(), false);
    refused("members-directive", &listed, &[ASSUME], names, ("refusal_free", &[]));
}

/// A macro's argument names a class that stays: at namespace scope, where it
/// needs a qualifier after the move, and in a member of a class derived from
/// it, where it needs none. One text could serve both, `::legacy::Fn`, and the
/// readings are refused for being unequal (`uses_disagree`). The first image
/// then has the old argument in the new namespace, where nothing declares `Fn`.
/// Written out, `get` moves.
#[test]
fn limit_a_macro_argument_read_in_two_scopes_ends_the_search() {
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
    let gcc_compilers = gccs("a program with a macro argument read in two scopes");
    for standard in STANDARDS {
        for (mode, stop) in
            [(ENGINE, "rejected"), (LADDERS, "base_verified"), (ORDINARY, "refusal_free")]
        {
            let run = run("argument", &files, standard, mode, &gcc_compilers);
            assert_eq!(run.stop(), stop, "{standard} {mode:?}");
            assert_eq!(run.published(&files), [""; 0], "{standard} {mode:?}");
            if mode == ENGINE {
                let place = ("u.h", argument..argument + 2);
                assert_eq!(run.places("uses_disagree"), [place], "{standard}");
                let image = run.text(run.only_image(), "u.h");
                assert_eq!(image.as_ref(), Some(&first), "{standard}");
            } else if mode == ORDINARY {
                let round = &wp463_ladders::rows(&run.summary, "rounds")[0];
                let refused = round.get("sites_by_reason").unwrap();
                assert_eq!(get_u64(refused, "uses_disagree"), Some(1), "{standard}");
            }
        }
    }
}
