//! WP-984, `spec/landed/migrate/WP-984.md`: with `--outcome-digest only` the front end's
//! outcome digest is the judge of a move. All programs are reduced from real code or made.
use super::super::emitted_images::compiled_by;
use super::super::equal_undecided::value;
use super::super::wp438_judge::run_text;
use super::*;

/// The column of a call is another one after the move. The records accept the reader, and
/// the digest is equal in core but for `position`. The program returns another number.
pub(super) const COLUMN: &str = "namespace legacy { inline int g() { return 7; } }
int main() { return legacy::g() - 7 + __builtin_COLUMN(); }\n";
/// Its digest is equal, and the records refuse it (WP-979).
const DIRECTIVE: &str = "#include \"dep/dep.h\"
#define SHARED part::shared
namespace legacy::part::shared { struct Own { int n; }; }
namespace legacy {
using namespace SHARED;
int own(const Info *i) { return i ? i->v() : Own{0}.n; }
}
int own() { return legacy::own(nullptr); }\n";
const DEP: (&str, &str) = (
    "dep/dep.h",
    "#pragma once
namespace legacy::part::shared { class Info { public: int v() const { return 1; } }; }\n",
);
const LINE: &str = "waive-class name-text \"names in the log only\"\n";
const ACCEPT: &str = "; the records accept this reader";

fn of_clang(_: &Path) -> String {
    clang().path.display().to_string()
}

/// The readers of the field `key` by their main file, each with what the digest says.
fn named<'a>(ended: &'a Ended, key: &str) -> Vec<(&'a str, &'a str)> {
    let of = get_field(&ended.ran.summary, key).unwrap_or_else(|| panic!("{}", ended.out));
    let named = rows(of, "named");
    assert_eq!(get_u64(of, "readers"), Some(named.len() as u64), "{of:?}");
    let main = |of| Path::new(get_str(of, "reader").unwrap()).file_name().unwrap();
    named.iter().map(|of| (main(of).to_str().unwrap(), get_str(of, "why").unwrap())).collect()
}

/// `equal`, `equal_in_core.name_text`, `refused_over_records` and
/// `records_accept_digest_unknown`. The first line of the output has the same.
fn who(ended: &Ended) -> [u64; 4] {
    let [equal, name, spelled, over, unknown] = who_spelled(ended);
    assert_eq!(spelled, 0, "{}", ended.out);
    [equal, name, over, unknown]
}

/// The same with `equal_in_core.spelled_text` in the middle.
fn who_spelled(ended: &Ended) -> [u64; 5] {
    let split = get_field(&ended.ran.summary, "decided_by_digest_as").unwrap();
    let core = get_field(split, "equal_in_core").unwrap();
    let of = |key| named(ended, key).len() as u64;
    let who @ [equal, name, spelled, over, unknown] = [
        get_u64(split, "equal").unwrap(),
        get_u64(core, "name_text").unwrap(),
        get_u64(core, "spelled_text").unwrap(),
        of("refused_over_records"),
        of("records_accept_digest_unknown"),
    ];
    // The line names the classes that have a reader.
    let classes = [(name, " (name_text)"), (spelled, " (spelled_text)")];
    let classes = classes.iter().filter(|(n, _)| *n > 0);
    let mut in_core: Vec<_> =
        classes.map(|(n, class)| format!("{n} equal_in_core{class}")).collect();
    if in_core.is_empty() {
        in_core.push("0 equal_in_core".into());
    }
    let line = format!(
        "; decided by the outcome digest: {equal} equal, {}, {over} refused_over_records, \
         {unknown} records_accept_digest_unknown",
        in_core.join(", ")
    );
    let first = ended.out.lines().next().unwrap();
    assert!(first.ends_with(&line), "{first}");
    who
}

/// Nothing is told that the base did not tell.
fn says_nothing_new(ended: &Ended) {
    for key in ["decided_by_digest_as", "refused_over_records", "records_accept_digest_unknown"] {
        assert!(get_field(&ended.ran.summary, key).is_none(), "{key}: {}", ended.out);
    }
    assert!(!ended.out.contains("over_records,"), "{}", ended.out);
    assert!(!ended.out.contains("decided by the outcome digest"), "{}", ended.out);
    let list = ended.conflicts.as_ref().map(|list| json::write_pretty(list).unwrap());
    assert!(!list.unwrap_or_default().contains(ACCEPT), "{}", ended.out);
}

/// §1, records accept and the digest is equal in core for another class. `only` refuses,
/// and the message says that the records accept. The compiled code differs, says Clang,
/// so the refusal is right. `first`, `off` and an open world say what they said.
#[test]
fn wp984_a_difference_refuses_a_reader_that_the_records_accept() {
    let case = program("wp984-column", COLUMN);
    for options in [&ONLY[..], &[ONLY[0], ONLY[1], CROSS]] {
        let ended = run_by("column", &case, of_clang, options);
        let item = ended.refused();
        assert_eq!(what(item), ["proof", "digest_different"], "{item:?}");
        assert_eq!(get_str(item, "label"), Some("gap"), "{item:?}");
        let why = "the outcome digest is equal in core: 1 live row(s) are not equal, first \
                   function `main()` equal in core but for position";
        assert_eq!(get_str(item, "message"), Some(&*format!("{why}{ACCEPT}")));
        assert_eq!(ended.table("accepted", "equal_in_core"), 1, "{}", ended.out);
        assert_eq!(who(&ended), [0, 0, 1, 0]);
        assert_eq!(named(&ended, "refused_over_records"), [("m.cpp", why)]);
        let line = |l: &str| {
            l.starts_with("refused by the outcome digest over the records: ") && l.ends_with(why)
        };
        assert!(ended.out.lines().any(line), "{}", ended.out);
    }
    for options in [&FIRST[..], &["--outcome-digest", "off"], &[]] {
        let ended = run_by("column-compiled", &case, of_clang, options);
        let item = ended.refused();
        assert_eq!(what(item), ["proof", "compiled"], "{item:?}");
        let message = get_str(item, "message").unwrap();
        assert!(message.starts_with("the compiler emits something else"), "{message}");
        says_nothing_new(&ended);
    }
    let open = run_by("column-open", &case, of_clang, &[ONLY[0], ONLY[1], OPEN_WORLD]);
    assert_eq!(what(open.refused()), ["proof", "digest_different"], "{}", open.out);
    says_nothing_new(&open);
}

/// §1, the accepted class. Without its line the item of WP-963 says that the records
/// accept. With it the reader is accepted and counted for its class.
#[test]
fn wp984_the_accepted_class_is_counted_apart() {
    let mut case = program("wp984-core", CORE);
    let ended = without_a_compiler("core", &case, &ONLY);
    refused_for_a_name(&ended);
    let message = get_str(ended.refused(), "message").unwrap();
    assert!(message.ends_with(ACCEPT), "{message}");
    assert_eq!(who(&ended), [0, 0, 1, 0]);
    case = Case::with_policy("wp984-core-line", LINE, &[("m.cpp", CORE)]);
    let ended = without_a_compiler("core-line", &case, &ONLY);
    ended.published();
    assert_eq!(who(&ended), [0, 1, 0, 0]);
}

/// §1, records accept and the digest is unknown: refused, as before WP-984, with the front
/// end's reason, and counted. The alias names the symbol of a function that moves as text.
/// Clang does not compile the image ("alias must point to a defined variable or
/// function"), so `first`, `off` and `only --cross-check-compiled` refuse the reader too.
#[test]
fn wp984_an_unknown_digest_publishes_nothing() {
    let main = "namespace acme { inline int there() { return 0; } }
namespace legacy {
int h() { return 5; }
int __attribute__((alias(\"_ZN6legacy1hEv\"))) ag();
}
int main() { return legacy::ag() - 5 + acme::there(); }\n";
    let case = program("wp984-alias", main);
    for options in [&ONLY[..], &[ONLY[0], ONLY[1], CROSS]] {
        let ended = run_by("alias", &case, of_clang, options);
        let item = ended.refused();
        assert_eq!(what(item), ["proof", "digest_unknown"], "{item:?}");
        let why = "the outcome digest is unknown: 1 live row(s) are not equal, first function \
                   `legacy::ag()` unknown: image: SymbolNameString";
        assert_eq!(get_str(item, "message"), Some(why));
        assert_eq!(ended.table("accepted", "unknown"), 1, "{}", ended.out);
        assert_eq!(who(&ended), [0, 0, 0, 1]);
        assert_eq!(named(&ended, "records_accept_digest_unknown"), [("m.cpp", why)]);
        let line = |l: &str| {
            let of = "accepted by the records, refused for an unknown outcome digest: ";
            l.starts_with(of) && l.ends_with(&format!("m.cpp: {why}"))
        };
        assert!(ended.out.lines().any(line), "{}", ended.out);
    }
    for options in [&FIRST[..], &["--outcome-digest", "off"]] {
        let ended = run_by("alias-compiled", &case, of_clang, options);
        assert_eq!(what(ended.refused()), ["proof", "compiled/image_rejected"], "{}", ended.out);
        says_nothing_new(&ended);
    }
}

/// §1, the second row: what the records cannot decide is no refusal over them.
#[test]
fn wp984_a_reader_that_the_records_cannot_decide_is_not_counted() {
    let assertion = "static_assert([] { return 4; }() == 4);\n";
    let column = format!("{assertion}{COLUMN}");
    let unknown = format!("{assertion}{UNNAMED_CLASS}");
    let equal = format!("{assertion}{CALL}");
    for (tag, main, digest, kind) in [
        ("equal", &equal, "equal", None),
        ("column", &column, "equal_in_core", Some("digest_different")),
        ("unknown", &unknown, "unknown", Some("digest_unknown")),
    ] {
        let case = program(&format!("wp984-undecided-{tag}"), main);
        let ended = without_a_compiler(&format!("undecided-{tag}"), &case, &ONLY);
        assert_eq!(ended.table("undecided", digest), 1, "{}", ended.out);
        assert_eq!(who(&ended), [u64::from(kind.is_none()), 0, 0, 0], "{tag}");
        let Some(kind) = kind else {
            ended.published();
            continue;
        };
        let items = rows(ended.conflicts.as_ref().unwrap(), "items");
        assert!(items.iter().any(|item| what(item) == ["proof", kind]), "{items:?}");
        assert!(!ended.ran.said.contains(ACCEPT) && ended.ran.patch.is_empty(), "{}", ended.out);
    }
}

/// §2: the command names a program that is not on this machine, and no option speaks of
/// it. The run ends as the one with Clang does.
#[test]
fn wp984_only_needs_no_compiler_on_the_machine() {
    let run = |tag: &str, main: &str, compiler: &str, options: &[&str]| {
        let root = test_root(&format!("wp984-bare-{tag}"));
        let rounds = root.join("rounds");
        let own = [&JUDGED[1..], options].concat();
        let own = [&own[..], &["--rounds-dir", rounds.to_str().unwrap()]].concat();
        let own = [&JUDGED[..1], &own[..]].concat();
        let (code, out) = run_text(&root, "40", main, "", &[DEP], (&own, STANDARD), |db| {
            compiled_by(db, compiler);
        });
        let read = |file: &str| fs::read_to_string(root.join(file)).unwrap_or_default();
        let list = json::parse(read("rounds/conflicts.json").as_bytes()).ok();
        let items = list.map(|list| {
            let of = |item: &Value| {
                ["class", "kind", "label", "message", "id"]
                    .map(|key| get_str(item, key).unwrap().to_owned())
            };
            rows(&list, "items").iter().map(of).collect::<Vec<_>>()
        });
        let summary = json::parse(read("summary.json").as_bytes()).ok();
        let told = summary.map(|summary| {
            let keys = [
                "decided_by_records",
                "not_decided",
                "decided_by_digest",
                "decided_by_digest_over_records",
                "front_end_reading_only",
            ];
            let split = get_field(&summary, "decided_by_digest_as").cloned();
            (keys.map(|key| get_u64(&summary, key)), split)
        });
        (code, read("final.patch"), items, told, out)
    };
    let own = clang().path.display().to_string();
    for (tag, main, end) in [("call", CALL, 0), ("directive", DIRECTIVE, 0), ("column", COLUMN, 1)]
    {
        let (code, patch, items, told, out) = run(tag, main, ABSENT, &ONLY);
        assert_eq!((code, patch.is_empty()), (end, end == 1), "{tag}: {out}");
        let (counts, _) = told.as_ref().unwrap_or_else(|| panic!("{tag}: {out}"));
        assert_eq!(counts[3], Some(u64::from(tag == "directive")), "{tag}: {out}");
        let with = run(tag, main, &own, &ONLY);
        assert_eq!((code, patch, items, told), (with.0, with.1, with.2, with.3), "{tag}");
        // Where a compiler can be asked, one has to be there, as before.
        for options in [&FIRST[..], &[ONLY[0], ONLY[1], CROSS], &["--outcome-digest", "off"]] {
            let (code, patch, _, told, out) = run(tag, main, ABSENT, options);
            assert_eq!((code, &*patch, told), (3, "", None), "{tag} {options:?}: {out}");
            assert!(out.contains("no compiler on this machine for "), "{out}");
        }
    }
}

/// The exit code, the output and the patch of a move whose command names a program that is
/// not on this machine. `closed`: the option `--closed-world` is given, to `slip plan` if
/// the run has its plan from there (`planned`), and to the run itself if not.
fn in_a_world(planned: bool, closed: bool) -> (i32, String, String) {
    let root = test_root(&format!("wp984-world-{planned}-{closed}"));
    let [src, store, patch] = ["src", "store", "final.patch"].map(|name| root.join(name));
    fs::create_dir_all(&src).unwrap();
    let main = "namespace legacy { inline int g() { return 7; } }\n\
                int main() { return legacy::g() - 7; }\n";
    fs::write(src.join("a.cpp"), main).unwrap();
    let own = oracle::oracle().as_command_word();
    let db = write_cdb_standard(&src, own, &["a.cpp"], STANDARD);
    compiled_by(&db, ABSENT);
    let world = if closed { &["--closed-world"][..] } else { &[] };
    let with = |words: &[&str], paths: &[(&str, &Path)]| {
        let mut args = os(words);
        args.extend(paths.iter().flat_map(|(flag, path)| [(*flag).into(), path.into()]));
        run_slip_env(&args, Some("1"))
    };
    let run = ["migrate", "run", "-j", "1", "--from", "legacy", "--to", "acme", JUDGED[0]];
    let run = [&run[..], &ONLY].concat();
    let paths = [("--owned", &*src), ("--store", &*store), ("--patch", &*patch)];
    let (code, out, err) = if planned {
        let words = [&["plan"], world].concat();
        let (code, out, err) = with(&words, &[("--db", &db), ("--store", &store)]);
        assert_eq!(code, 0, "{out}{err}");
        let id = out.lines().next().unwrap().split_whitespace().last().unwrap();
        with(&[&run[..], &["--plan", id]].concat(), &paths)
    } else {
        with(&[&run[..], world].concat(), &[&paths[..], &[("--db", &db)]].concat())
    };
    (code, format!("{out}{err}"), fs::read_to_string(patch).unwrap_or_default())
}

/// §2: the closed world is the one of the plan, wherever the plan is from. In it no
/// compiler is looked up, and the digest judges.
#[test]
fn wp984_a_plan_of_a_closed_world_needs_no_compiler() {
    let [given, planned] = [false, true].map(|planned| in_a_world(planned, true));
    for (code, out, patch) in [&given, &planned] {
        assert_eq!(*code, 0, "{out}");
        assert!(out.contains("; decided by the outcome digest: 1 equal, "), "{out}");
        assert!(patch.contains("+namespace acme {"), "{patch}");
    }
    // The first two lines name the file, which is another one for each run.
    let hunks = |patch: &str| patch.lines().skip(2).map(str::to_owned).collect::<Vec<_>>();
    assert_eq!(hunks(&given.2), hunks(&planned.2));
}

/// §2: in an open world a compiler can be asked, so one has to be there, as before WP-984.
#[test]
fn wp984_an_open_world_needs_the_compiler() {
    for planned in [false, true] {
        let (code, out, patch) = in_a_world(planned, false);
        assert_eq!((code, &*patch), (3, ""), "{out}");
        assert!(out.contains("no compiler on this machine for "), "{out}");
    }
}

/// §2: a command that the front end does not take has no digest, so its compiler is looked
/// up, and is the only one that is missed.
#[test]
fn wp984_a_command_that_the_front_end_does_not_take_needs_its_compiler() {
    let root = test_root("wp984-outside");
    let options = [&JUDGED[..], &ONLY].concat();
    let files = [DEP, ("low.S", ".text\n")];
    let (code, out) = run_text(&root, "40", CALL, "", &files, (&options, STANDARD), |db| {
        compiled_by(db, ABSENT);
        let raw = fs::read_to_string(db).unwrap();
        let src = db.parent().unwrap().display();
        let low = format!(
            ",{{\"directory\":\"{src}\",\"file\":\"low.S\",\"arguments\":[\"/nowhere/bin/cc\",\
             \"-c\",\"low.S\"]}}]"
        );
        fs::write(db, raw.trim_end().strip_suffix(']').unwrap().to_owned() + &low).unwrap();
    });
    assert_eq!((code, root.join("final.patch").exists()), (3, false), "{out}");
    assert!(
        out.contains("no compiler on this machine for `/nowhere/bin/cc` (1 commands)"),
        "{out}"
    );
    assert!(!out.contains(ABSENT), "{out}");
}

/// §2: beside `only` the cross-check asks the compiler of each reader that the digest
/// accepts, and other code refuses it.
#[test]
fn wp984_the_cross_check_refuses_what_differs() {
    let valued =
        format!("#ifndef VALUE\n#define VALUE 7\n#endif\n{}", CALL.replace("7; }", "VALUE; }"));
    let case = program("wp984-cross", &valued);
    let options = [&ONLY[..], &[CROSS]].concat();
    let agrees = run_by("only-agrees", &case, of_clang, &options);
    agrees.published();
    assert_eq!((who(&agrees), agrees.count("front_end_reading_only")), ([1, 0, 0, 0], Some(0)));
    let differs =
        run_by("only-differs", &case, |tools| clang_for_images(tools, "-DVALUE=8"), &options);
    assert_eq!(what(differs.refused()), ["proof", "digest_disagrees"], "{}", differs.out);
    assert_eq!(who(&differs), [0; 4], "{}", differs.out);
}

/// §3: one reader is refused over the records, and the digest accepts the other over them.
/// Nothing is published, and the summary names both.
#[test]
fn wp984_two_readers_that_the_digest_judges_otherwise() {
    let files = [("m.cpp", COLUMN), ("other.cpp", DIRECTIVE), DEP];
    let ended = without_a_compiler("two", &Case::new("wp984-two", &files), &ONLY);
    assert_eq!(what(ended.refused()), ["proof", "digest_different"], "{}", ended.out);
    assert_eq!(who(&ended), [1, 0, 1, 0]);
    let [(main, _)] = named(&ended, "refused_over_records")[..] else { panic!("{}", ended.out) };
    assert_eq!(main, "m.cpp");
    let [over] = rows(&ended.ran.summary, "overruled_records") else { panic!("{}", ended.out) };
    assert!(get_str(over, "reader").unwrap().ends_with("other.cpp"), "{over:?}");
}

/// §3: each reader is counted by its own cell. One is accepted for a text, by the line or
/// by the rule of WP-982, and another one is refused over the records and holds the image
/// back, or is published unconfirmed. The first is in the same count each time.
#[test]
fn wp984_a_reader_is_counted_by_its_own_cell() {
    let column = "namespace legacy { inline int c() { return 7; } }
int fa();
int main() { return legacy::c() - 7 + __builtin_COLUMN() + fa(); }\n";
    let name =
        "namespace legacy { inline int g() { if (false) (void)__PRETTY_FUNCTION__[0]; return 7; } }
int fa() { return legacy::g() - 7; }\n";
    let spelled = "#define STR(x) (sizeof(x) ? #x : \"\")
inline void report(const char *) {}
namespace legacy { struct T { int n; }; inline int g() { report(STR(legacy::T)); return 7; } }
int fa() { return legacy::g() - 7; }\n";
    let column_reader = "--publish-unconfirmed=MAIN";
    let own = "--publish-unconfirmed=ROOT/src/a.cpp";
    for (tag, policy, text, core) in [
        ("name", LINE, name, [1, 0]),
        ("no-line", "", name, [0, 0]),
        ("spelled", "", spelled, [0, 1]),
        ("spelled-line", LINE, spelled, [0, 1]),
    ] {
        let files = [("m.cpp", column), ("a.cpp", text)];
        let case = Case::with_policy(&format!("wp984-cell-{tag}"), policy, &files);
        let over = 2 - core[0] - core[1];
        let wanted = [0, core[0], core[1], over, 0];
        let ended = without_a_compiler(&format!("cell-{tag}"), &case, &ONLY);
        assert_eq!((ended.code, &*ended.ran.patch), (1, ""), "{tag}: {}", ended.out);
        assert_eq!(who_spelled(&ended), wanted, "{tag}: {}", ended.out);
        let mut refused = named(&ended, "refused_over_records");
        refused.sort_unstable();
        let refused: Vec<_> = refused.iter().map(|(main, _)| *main).collect();
        assert_eq!(refused, ["a.cpp", "m.cpp"][2 - usize::try_from(over).unwrap()..], "{tag}");

        // Released itself, the reader of the class is in the same count.
        for (n, released) in [&[column_reader][..], &[column_reader, own]].iter().enumerate() {
            let options = [&ONLY[..], released].concat();
            let ended = without_a_compiler(&format!("cell-{tag}-released-{n}"), &case, &options);
            assert_eq!(who_spelled(&ended), wanted, "{tag}, released: {}", ended.out);
            let held = tag == "no-line" && n == 0;
            assert_eq!(ended.ran.patch.is_empty(), held, "{tag}: {}", ended.out);
        }
    }
}

/// §3: a reader that is accepted for its texts over rows of the records (WP-990) is counted
/// for its class and not as equal, and its rows are told, by the line or by the rule, also
/// where another reader holds the image back.
#[test]
fn wp984_a_reader_accepted_for_texts_over_the_records_is_told_with_its_rows() {
    let name = "report(who<legacy::U>());";
    let spelled = "report(STR(legacy::U));";
    let text = |says: &str| {
        let more = "#define STR(x) (sizeof(x) ? #x : \"\")
inline void report(const char *) {}
template <class T> const char *who() { return __PRETTY_FUNCTION__; }
namespace legacy { struct U { int n; }; }\n";
        let own = DIRECTIVE.replace("int own() { return", &format!("int own() {{ {says} return"));
        own.replacen('\n', &format!("\n{more}"), 1)
    };
    for (tag, policy, says, core) in
        [("name", LINE, name, [1, 0]), ("spelled", "", spelled, [0, 1])]
    {
        let text = text(says);
        for beside in [false, true] {
            let mut files = vec![("m.cpp", &*text), DEP];
            files.extend(beside.then_some(("n.cpp", COLUMN)));
            let tag = format!("over-{tag}-{beside}");
            let case = Case::with_policy(&format!("wp984-{tag}"), policy, &files);
            let ended = without_a_compiler(&tag, &case, &ONLY);
            assert_eq!((ended.code, ended.ran.patch.is_empty()), (i32::from(beside), beside));
            let wanted = [0, core[0], core[1], u64::from(beside), 0];
            assert_eq!(who_spelled(&ended), wanted, "{tag}: {}", ended.out);
            let over = "decided_by_digest_over_records";
            assert_eq!(ended.count(over), Some(1), "{tag}: {}", ended.out);
            let list = ended.conflicts.as_ref().filter(|_| beside);
            assert_eq!(list.map(|list| get_u64(list, over)), beside.then_some(Some(1)), "{tag}");
            let [of] = rows(&ended.ran.summary, "overruled_records") else {
                panic!("{tag}: {}", ended.out)
            };
            assert!(get_str(of, "reader").unwrap().ends_with("m.cpp"), "{of:?}");
            assert!(!rows(of, "rows").is_empty(), "{of:?}");
            // No compiler said more of it, also where it is not published.
            assert_eq!(ended.count("front_end_reading_only"), Some(1), "{tag}: {}", ended.out);
            // The item of the line stands in the list, so the reader is with those that hold
            // the image back. One of the rule has none.
            let control = wp463_ladders::report(&ended.ran.summary).get("judged_control");
            let held = control.and_then(|c| c.get("unpublished")).map(|of| rows(of, "readers"));
            assert_eq!(held.map(<[_]>::len), beside.then_some(1 + usize::from(!policy.is_empty())));
            let line = "records overruled by an outcome digest equal but for texts: ";
            assert!(ended.out.lines().any(|l| l.starts_with(line)), "{tag}: {}", ended.out);
            let first = ended.out.lines().next().unwrap();
            // A run that publishes nothing says no such count there.
            assert_eq!(first.contains(", records_overruled 1"), !beside, "{first}");
        }
    }
}

/// §4, a known limit, and the end is WRONG: the length of a string made from a name is a
/// number in the code. The digest has `name_text` alone, so with the line of WP-963 `only`
/// publishes, and the program returns 13 and not 15. `first` refuses the reader with the
/// line, and `only` without it.
#[test]
fn wp984_known_limit_the_length_of_a_name_is_of_the_class() {
    let main = "namespace legacy {
inline int g() { return __builtin_strlen(__PRETTY_FUNCTION__); }
}
int main() { return legacy::g(); }\n";
    let case = Case::with_policy("wp984-length", LINE, &[("m.cpp", main)]);
    let ended = run_by("length", &case, of_clang, &ONLY);
    assert_eq!(ended.code, 0, "{}", ended.out);
    let [source, image] = moved(&ended.ran, &clang(), STANDARD, [15, 13]);
    let optimized = [source, image].map(|tree| value(&clang(), STANDARD, &tree, "-O2"));
    assert_eq!((optimized, who(&ended)), ([15, 13], [0, 1, 0, 0]));

    let first = run_by("length-first", &case, of_clang, &FIRST);
    let message = get_str(first.refused(), "message").unwrap();
    assert!(message.contains("the operand 15 became 13"), "{message}");
    refused_for_a_name(&run_by("length-none", &program("wp984-length", main), of_clang, &ONLY));
}
