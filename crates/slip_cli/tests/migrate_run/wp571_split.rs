//! WP-571. An image which leaves one declaration of a mover under the old
//! name still parses, and each reader can agree with its own pre-image.
//! Only the program fails to link. Verify's stale row names the entity.
use super::conflict_list::strings;
use super::one_pass::ONE_PASS;
use super::wp438_judge::{run_configured, run_to_end};
use super::wp463_ladders::rows;
use super::*;
use std::collections::{BTreeMap, BTreeSet};

pub(super) const OPEN: &str = "#define OPEN namespace legacy\n";
pub(super) const USER: &str = "namespace legacy { void f(); }\nint main() { legacy::f(); }\n";
pub(super) const WRAP: &str =
    "#define WRAP(...) __VA_ARGS__ extern const char *const s = #__VA_ARGS__;\n";
/// The first opening comes from an eligible definition, the second from
/// one that is also stringized.
const STRINGIZED: &str = "#define BOTH OPEN { void f(); } WRAP(namespace legacy { void f() {} })\n";
pub(super) const LADDERS: &[&str] = &["--site-ladders"];
/// Two passes, where a judgment finds the split. With one pass a mover with an
/// opening that is not written stays before it (WP-726).
const REPAIR: &[&str] = &["--site-ladders", "--passes", "2"];

/// A run of the judged control that publishes nothing, since `movers` stay for openings
/// that are not written (WP-980). Its summary, and the steps file for the next run.
pub(super) fn listed_first(
    standard: &str,
    tag: &str,
    main: &str,
    extra: &[(&str, &str)],
    policy: &str,
    options: &[&str],
    movers: &[&str],
) -> (Value, String) {
    let root = test_root(&format!("{tag}-first"));
    let rounds = root.join("rounds");
    let options = [options, &["--rounds-dir", rounds.to_str().unwrap()]].concat();
    let parse = (&options[..], standard);
    let (code, said, summary) = run_to_end(&root, "5", main, policy, extra, parse, |_| {});
    assert_eq!((code, get_str(&summary, "stop_reason")), (1, Some("conflicts")), "{tag}: {said}");
    assert!(!root.join("final.patch").exists(), "{tag}: {said}");
    assert_eq!(strings(&summary, "openings_not_written_movers"), movers, "{tag}: {said}");
    (summary, fs::read_to_string(rounds.join("steps.next")).unwrap())
}

/// The end with one pass of a program whose split is judged with two. The units
/// `stay` have an opening that is not written, and stay before the first image
/// is judged. The judged control wants them declared, and then publishes the same. `written` are the new lines, `moved` and `code` the movers and what
/// the program returns.
pub(super) fn with_one_pass(
    tag: &str,
    main: &str,
    extra: &[(&str, &str)],
    policy: &str,
    stay: &[&str],
    (written, [moved, stayed], code): (&[&str], [u64; 2], i32),
) {
    for standard in ["c++17", "c++20", "c++23"] {
        for mode in [ONE_PASS, &["--site-ladders"]] {
            let tag = format!("{tag}-one-pass-{standard}{}", mode[0]);
            let first = (mode == ONE_PASS)
                .then(|| listed_first(standard, &tag, main, extra, policy, mode, stay));
            let policy = first.as_ref().map_or(policy, |(_, lines)| lines);
            let run = migrate_at(standard, &tag, main, extra, policy, mode, None);
            let stop = if written.is_empty() { "base_verified" } else { "refusal_free" };
            assert_eq!((run.stop(), run.code), (stop, code), "{tag}: {:?}", run.summary);
            let kept = first.as_ref().map_or(&run.summary, |(summary, _)| summary);
            let ladders = wp463_ladders::report(kept);
            let [plan] = rows(ladders, "unwritten_openings") else { panic!("{tag}: {ladders:?}") };
            let mut names: Vec<_> =
                rows(plan, "units").iter().map(|u| get_str(u, "name").unwrap()).collect();
            names.sort_unstable();
            assert_eq!(names, stay, "{tag}");
            assert!(rows(&run.summary, "refutations").is_empty(), "{tag}: {:?}", run.summary);
            if let Some(control) = ladders.get("judged_control") {
                assert_eq!(get_u64(control, "judgments"), Some(1), "{tag}");
                assert!(rows(control, "stays").is_empty(), "{tag}: {control:?}");
            }
            let census = get_field(&run.summary, "stayer_census").unwrap();
            let counts = ["movers", "stayers"].map(|side| get_u64(census, side).unwrap());
            assert_eq!(counts, [moved, stayed], "{tag}");
            let new = |l: &&str| l.starts_with('+') && !l.starts_with("+++");
            let lines: Vec<_> = run.patch.lines().filter(new).map(|l| &l[1..]).collect();
            assert_eq!(lines, written, "{tag}");
        }
    }
}

pub(super) struct Run {
    pub(super) root: case_scratch::Scratch,
    pub(super) summary: Value,
    pub(super) patch: String,
    /// What both programs return.
    pub(super) code: i32,
    /// Not written by a run which publishes nothing.
    pub(super) declared: Option<Declared>,
}

/// [`migrate_at`] C++20.
pub(super) fn migrate(
    tag: &str,
    main: &str,
    extra: &[(&str, &str)],
    policy: &str,
    options: &[&str],
    define: Option<&str>,
) -> Run {
    migrate_at("c++20", tag, main, extra, policy, options, define)
}

/// Migrate `main` and `extra` (`define` is `-D` for every unit), then
/// build a program from the sources and one from the published image. Both
/// must return the same value.
pub(super) fn migrate_at(
    standard: &str,
    tag: &str,
    main: &str,
    extra: &[(&str, &str)],
    policy: &str,
    options: &[&str],
    define: Option<&str>,
) -> Run {
    let (run, [before, after]) =
        migrate_values(standard, tag, main, extra, policy, options, define);
    assert_eq!(before.0, after.0, "{tag}: {}", run.patch);
    run
}

/// [`migrate_at`] C++23 with `judge_rounds` judgments.
pub(super) fn migrate_within(
    judge_rounds: u64,
    tag: &str,
    main: &str,
    extra: &[(&str, &str)],
    policy: &str,
    options: &[&str],
    define: Option<&str>,
) -> Run {
    let define = define.map(|text| format!("-D{text}"));
    let flags: Vec<_> = ["-std=c++23"].into_iter().chain(define.as_deref()).collect();
    migrate_limited(&judge_rounds.to_string(), &flags, tag, main, extra, policy, options)
}

/// As [`migrate_at`], returning what each program returned and wrote.
pub(super) fn migrate_values(
    standard: &str,
    tag: &str,
    main: &str,
    extra: &[(&str, &str)],
    policy: &str,
    options: &[&str],
    define: Option<&str>,
) -> (Run, [(i32, String); 2]) {
    let flags = [Some(format!("-std={standard}")), define.map(|text| format!("-D{text}"))];
    let flags: Vec<_> = flags.iter().flatten().map(String::as_str).collect();
    values_with("5", &flags, tag, main, extra, policy, options)
}

/// As [`migrate_at`], with `flags` as those of every unit.
pub(super) fn migrate_flags(
    flags: &[&str],
    tag: &str,
    main: &str,
    extra: &[(&str, &str)],
    policy: &str,
    options: &[&str],
) -> Run {
    migrate_limited("5", flags, tag, main, extra, policy, options)
}

pub(super) fn migrate_limited(
    judge_rounds: &str,
    flags: &[&str],
    tag: &str,
    main: &str,
    extra: &[(&str, &str)],
    policy: &str,
    options: &[&str],
) -> Run {
    let (run, [before, after]) =
        values_with(judge_rounds, flags, tag, main, extra, policy, options);
    assert_eq!(before.0, after.0, "{tag}: {}", run.patch);
    run
}

fn values_with(
    judge_rounds: &str,
    flags: &[&str],
    tag: &str,
    main: &str,
    extra: &[(&str, &str)],
    policy: &str,
    options: &[&str],
) -> (Run, [(i32, String); 2]) {
    let root = test_root(tag);
    let declared = root.join("declared.decl");
    let options: Vec<_> =
        options.iter().copied().chain(["--declared", declared.to_str().unwrap()]).collect();
    let summary = run_configured(&root, judge_rounds, main, policy, extra, &options, |db| {
        let raw = fs::read_to_string(db).unwrap();
        let with = format!("\"{}\"", flags.join("\", \""));
        fs::write(db, raw.replace("\"-std=c++20\"", &with)).unwrap();
    });
    let src = root.join("src");
    let units = extra.iter().map(|(path, _)| *path).chain(["m.cpp"]);
    let units: Vec<_> = units.filter(|p| Path::new(p).extension().unwrap() == "cpp").collect();
    let build = |vfs: Option<PathBuf>| {
        let mut clang = oracle::oracle().link();
        clang.args(flags).arg(format!("-I{}", src.display()));
        if let Some(vfs) = vfs {
            clang.arg("-ivfsoverlay").arg(vfs);
        }
        let out = clang.args(units.iter().map(|u| src.join(u))).arg("-o").arg(root.join("prog"));
        out.output().unwrap()
    };
    // Not written when nothing is published.
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    let published = (!patch.is_empty()).then(|| root.join("vfs.json"));
    let values = [("sources", None), ("image", published)].map(|(image, vfs)| {
        let out = build(vfs);
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{tag} {image}: {err}\n{patch}\n{summary:?}");
        let out = proc::program(root.join("prog")).output().unwrap();
        (out.status.code().unwrap(), String::from_utf8(out.stdout).unwrap())
    });
    steps_change_files(tag, &root, &summary);
    let declared = fs::read(declared).ok().map(|raw| Declared::from_bytes(&raw).unwrap());
    (Run { root, summary, patch, code: values[0].0, declared }, values)
}

/// How many steps the judged control judged (WP-610). The search tells whether
/// a reader's input changed by the files alone, but an image has obligations
/// and a declaration too. So every step has to change the text of a file.
pub(super) fn steps_change_files(tag: &str, root: &Path, summary: &Value) -> usize {
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let files = |image: &Value| -> BTreeMap<_, _> {
        let id = Digest::from_hex(get_str(image, "overlay").unwrap()).unwrap();
        let raw = store.read_object(Object::Overlay, &id).unwrap().unwrap();
        let files = Overlay::from_bytes(&raw).unwrap().files;
        files.into_iter().filter(|f| f.pre != f.post).map(|f| (f.path, f.post)).collect()
    };
    let mut steps = 0;
    let rounds = get_field(summary, "rounds").and_then(Value::as_array).into_iter().flatten();
    let controls = rounds.filter_map(|r| r.get("site_ladders")?.get("judged_control"));
    for trial in controls
        .filter_map(|c| c.get("generations")?.as_array())
        .flatten()
        .filter_map(|g| g.get("trials")?.as_array())
        .flatten()
        .filter(|t| matches!(t.get("declined"), None | Some(Value::Null)))
    {
        let [before, after] = ["control", "image"].map(|side| get_field(trial, side).unwrap());
        assert_ne!(files(before), files(after), "{tag}: {trial:?}");
        steps += 1;
    }
    steps
}

impl Run {
    pub(super) fn stop(&self) -> &str {
        get_str(&self.summary, "stop_reason").unwrap()
    }

    /// The reported sides, by `movers` or `stayers`.
    pub(super) fn side(&self, side: &str) -> BTreeSet<Digest> {
        let sides = get_field(&self.summary, "sides").unwrap();
        let ids = rows(sides, side).iter().map(|v| {
            let Value::Str(id) = v else { panic!("{v:?}") };
            Digest::from_hex(id).unwrap()
        });
        ids.collect()
    }

    /// All units of these programs have program-wide keys, so the stored
    /// declaration keeps exactly the reported stayers.
    pub fn sides_agree(&self) {
        let movers = self.side("movers");
        let Some(declared) = &self.declared else {
            assert!(movers.is_empty(), "{:?}", self.summary);
            return;
        };
        let kept: BTreeSet<_> = declared.kept().iter().copied().collect();
        assert_eq!(kept, self.side("stayers"), "{:?}", self.summary);
        assert!(kept.is_disjoint(&movers));
    }

    /// The main files of the readers the summary lists as not accepted.
    pub(super) fn held_back_by(&self) -> Vec<&str> {
        let Some(list) = get_field(&self.summary, "not_accepted") else { return vec![] };
        let mains = rows(list, "readers").iter().map(|r| get_str(r, "main").unwrap());
        mains.map(|main| main.rsplit_once('/').unwrap().1).collect()
    }

    /// Verify does not accept a reader of the last image, so nothing is
    /// published, and the last round says so as the summary does. Both list
    /// the readers, each with its first reason, and the printed line has one.
    pub(super) fn withheld(&self, tag: &str) {
        assert_eq!(self.stop(), "reader_not_accepted", "{tag}: {:?}", self.summary);
        assert!(self.patch.is_empty(), "{tag}: {}", self.patch);
        assert!(self.declared.is_none(), "{tag}");
        assert!(self.side("movers").is_empty(), "{tag}: {:?}", self.summary);
        let stayers = self.side("stayers").len() as u64;
        let last = rows(&self.summary, "rounds").last().unwrap();
        assert_eq!(get_str(last, "stop_reason"), Some("reader_not_accepted"), "{tag}: {last:?}");
        for field in ["edit_set_id", "edit_set_state"] {
            assert_eq!(get_field(last, field), Some(&Value::Null), "{tag}: {last:?}");
        }
        for (field, count) in [("edits", 0), ("movers", 0), ("stayers", stayers)] {
            assert_eq!(get_u64(last, field), Some(count), "{tag} {field}: {last:?}");
        }
        let ladders = get_field(last, "site_ladders").unwrap();
        assert!(rows(ladders, "aliases").is_empty(), "{tag}: {ladders:?}");
        let unaccepted = get_field(&self.summary, "not_accepted").unwrap();
        assert_eq!(get_field(last, "not_accepted"), Some(unaccepted), "{tag}");
        let readers = rows(unaccepted, "readers");
        assert!(!readers.is_empty(), "{tag}: {last:?}");
        assert_eq!(
            get_u64(unaccepted, "count"),
            Some(readers.len() as u64),
            "{tag}: {unaccepted:?}"
        );
        assert_eq!(get_u64(unaccepted, "omitted"), Some(0), "{tag}: {unaccepted:?}");
        for reader in readers {
            let reason = get_field(reader, "reason").unwrap();
            assert!(get_str(reason, "reason").is_some(), "{tag}: {reader:?}");
        }
        let main = get_str(&readers[0], "main").unwrap();
        let line = format!(", {} reader(s) not accepted, first {main}\n", readers.len());
        let printed = fs::read_to_string(self.root.join("stdout")).unwrap();
        assert!(printed.contains(&line), "{tag}: {printed}");
        let refused = Value::Str("edit_set_refused:verify_rejected".into());
        let units = rows(&self.summary, "units");
        // A unit refused for a reason of its own keeps that reason only.
        let reasons = |u: &Value| rows(u, "final_refusal_reasons").to_vec();
        let told = units.iter().any(|u| reasons(u).contains(&refused))
            || units.iter().all(|u| !reasons(u).is_empty());
        assert!(told, "{tag}: {units:?}");
    }

    /// The gate named `entity`, and with its pin nothing is left to write.
    fn refuted_to_nothing(&self, entity: &str) {
        assert_eq!(self.stop(), "base_verified", "{:?}", self.summary);
        assert!(self.patch.is_empty(), "{}", self.patch);
        assert!(self.side("movers").is_empty(), "{:?}", self.summary);
        self.sides_agree();
        let [(name, Some(pin))] = self.splits("kept_via")[..] else { panic!("{:?}", self.summary) };
        assert_eq!(name, entity);
        assert!(self.side("stayers").contains(&Digest::from_hex(pin).unwrap()), "{entity}");
    }

    /// The refutations by stale rows of kind `why`, as `(entity's name, the
    /// pin)`. No row has another kind.
    pub(super) fn splits(&self, why: &str) -> Vec<(&str, Option<&str>)> {
        rows(&self.summary, "refutations")
            .iter()
            .filter(|r| get_str(r, "cause") == Some("split"))
            .map(|r| {
                assert_eq!(get_str(r, "why"), Some(why));
                assert!(get_str(r, "main").is_some());
                (get_str(r, "name").unwrap(), get_str(r, "pin"))
            })
            .collect()
    }
}

/// The five programs: another file, header, or parameter holds the second
/// opening. `planned` is whether planning already sees it.
pub(super) fn programs(mut each: impl FnMut(&str, &str, &[(&str, &str)], Option<&str>, bool)) {
    let two = "#define BOTH OPEN { void f(); } namespace legacy { void f() {} }\n";
    let user = ("b.cpp", USER);
    each("two-file", &format!("{OPEN}{WRAP}{STRINGIZED}BOTH\n"), &[user], None, true);
    each(
        "shared-header",
        &format!("{OPEN}#include \"defs.h\"\nBOTH\n"),
        &[
            user,
            ("c.cpp", "#define OPEN namespace q\n#include \"defs.h\"\nnamespace shadow { BOTH }\n"),
            ("defs.h", two),
        ],
        None,
        true,
    );
    each(
        "macro-argument",
        &format!(
            "{OPEN}#define BOTH(N) OPEN {{ void f(); }} namespace N {{ void f() {{}} }}\nBOTH(legacy)\n"
        ),
        &[user],
        None,
        false,
    );
    each(
        "two-uses",
        &format!(
            "{OPEN}#define BOTH OPEN {{ void f(); }} namespace legacy {{ void f() {{}}\nBOTH }}\n"
        ),
        &[user],
        None,
        false,
    );
    each(
        "command-line",
        &format!("{OPEN}#define BOTH OPEN {{ void f(); }} TAIL\nBOTH\n"),
        &[user],
        Some("TAIL=namespace legacy { void f() {} }"),
        false,
    );
}

#[test]
fn wp571_no_image_splits_an_entity() {
    programs(|name, main, extra, define, planned| {
        let run = migrate(&format!("wp571-{name}-ladders"), main, extra, "", LADDERS, define);
        assert!(run.patch.is_empty(), "{name}: {}", run.patch);
        assert!(run.side("movers").is_empty(), "{name}: {:?}", run.summary);
        run.sides_agree();
        // The rows planning reads settle f before any edit. For the
        // others the judge has to refute the first image.
        assert_eq!(run.stop(), "base_verified", "{name}");
        if planned {
            assert!(run.splits("direct").is_empty(), "{name}: {:?}", run.summary);
        } else {
            let [(entity, Some(_))] = run.splits("direct")[..] else { panic!("{:?}", run.summary) };
            assert_eq!(entity, "legacy::f()", "{name}");
        }
    });
}

/// The opening around the definition cannot be written, for a macro body beside
/// it. With ladders its refusal pins nothing and the
/// site has no candidate, but the declaration's opening is still written.
#[test]
fn wp571_a_refused_opening_keeps_the_declaration() {
    refused_openings_of_a_definition(|name, main, extra, policy| {
        let end = (&[][..], [0, 2], 0);
        with_one_pass(
            &format!("wp571-refused-{name}"),
            main,
            extra,
            policy,
            &["legacy::user()"],
            end,
        );
    });
}

/// The same programs where a judgment finds the split.
#[test]
fn wp571_a_refused_opening_keeps_the_declaration_with_two_passes() {
    refused_openings_of_a_definition(|name, main, extra, policy| {
        let run = migrate(&format!("wp571-refused-{name}"), main, extra, policy, REPAIR, None);
        run.refuted_to_nothing("acme::user()");
    });
}

fn refused_openings_of_a_definition(check: impl Fn(&str, &str, &[(&str, &str)], &str)) {
    let body = "#define TWO int st() { return 0; } int user() { return 1; }\n\
                namespace legacy { TWO }\n";
    let declare = "namespace legacy { int user(); }\n";
    let programs = [
        ("body", format!("{declare}int main() {{ return legacy::user() - 1; }}\n")),
        // The split image links, so nothing but the namespaces shows it.
        ("not-called", format!("{declare}int main() {{ return 0; }}\n")),
    ];
    for (name, main) in programs {
        check(name, &main, &[("b.cpp", body)], "stay legacy::st\n");
    }
}

/// A directive beside the definition refuses no opening (WP-1074): the definition
/// moves with its declaration, and the call finds `ext::k` as before.
#[test]
fn wp571_a_directive_beside_a_definition_moves_with_it() {
    let ext = "namespace ext { inline int k(long) { return 1; } }";
    let around = format!("{ext} inline int k(...) {{ return 2; }}\n");
    let include = "#include \"h1.h\"\n";
    let declare = "namespace legacy { int user(); }\n";
    let with_f = format!(
        "{include}namespace legacy {{ int f() {{ return 0; }} }}\n{declare}\
         int main() {{ return legacy::user() - 1; }}\n"
    );
    let define = "using namespace ext; int user() { return k(0); }";
    let header = Some(("h1.h", around.as_str()));
    let programs = [
        ("between", with_f.clone(), include, "int g() { return 0; } ", header, "stay legacy::f\n"),
        ("first", with_f, include, "", header, "stay legacy::f\n"),
        ("not-called", format!("{declare}int main() {{ return 0; }}\n"), "", "", None, ""),
    ];
    for (name, main, include, before, header, policy) in programs {
        let top = if header.is_some() { include.to_owned() } else { format!("{ext}\n") };
        let other = format!("{top}namespace legacy {{ {before}{define} }}\n");
        let extra: Vec<_> = [("b.cpp", other.as_str())].into_iter().chain(header).collect();
        for (mode, options) in
            [("judged", &["--judged-control"][..]), ("ladders", LADDERS), ("two-passes", REPAIR)]
        {
            for standard in ["c++17", "c++20", "c++23"] {
                let tag = format!("wp571-directive-{name}-{mode}-{standard}");
                let run = migrate_at(standard, &tag, &main, &extra, policy, options, None);
                assert_eq!((run.stop(), run.code), ("refusal_free", 0), "{tag}: {:?}", run.summary);
                for line in [
                    "+namespace acme { int user(); }\n".to_owned(),
                    format!("+namespace acme {{ {before}{define} }}\n"),
                ] {
                    assert!(run.patch.contains(&line), "{tag}: {line}{}", run.patch);
                }
                assert!(rows(&run.summary, "refutations").is_empty(), "{tag}: {:?}", run.summary);
                let stayers = usize::from(!policy.is_empty());
                assert_eq!(run.side("stayers").len(), stayers, "{tag}: {:?}", run.summary);
            }
        }
    }
}

/// A macro argument spells the name of the definition. Its opening moves,
/// but the declaration shares a macro body with a function that stays.
#[test]
fn wp571_a_definition_named_by_an_argument() {
    definitions_named_by_an_argument(|name, main, extra, _| {
        let tag = format!("wp571-argument-{name}");
        let kept = if name == "function" { "legacy::f()" } else { "legacy::v" };
        with_one_pass(&tag, main, extra, "stay legacy::keep\n", &[kept], (&[], [0, 2], 3));
    });
}

/// The same programs where a judgment finds the split.
#[test]
fn wp571_a_definition_named_by_an_argument_with_two_passes() {
    definitions_named_by_an_argument(|name, main, extra, entity| {
        let tag = format!("wp571-argument-{name}-ladder");
        let run = migrate(&tag, main, extra, "stay legacy::keep\n", REPAIR, None);
        run.refuted_to_nothing(entity);
    });
}

fn definitions_named_by_an_argument(check: impl Fn(&str, &str, &[(&str, &str)], &str)) {
    let user = ("b.cpp", "#include \"fwd.h\"\nint main() { return legacy::keep(); }\n");
    for (name, declare, read, define, entity) in [
        ("function", "int f();", "f()", "int HEAD(f)() { return 3; }", "acme::f()"),
        ("variable", "extern int v;", "v", "int HEAD(v) = 3;", "acme::v"),
    ] {
        let header = format!(
            "#define HEAD(x) x\nnamespace legacy {{\n\
             #define BOTH {declare} inline int keep() {{ return {read}; }}\nBOTH\n}}\n"
        );
        let main = format!("#include \"fwd.h\"\nnamespace legacy {{ {define} }}\n");
        let extra = [("fwd.h", header.as_str()), user];
        check(name, &main, &extra, entity);
    }
}

/// Only the refuted entity is pinned. A stay the policy asked for costs
/// nothing more.
#[test]
fn wp571_an_unrelated_mover_still_moves() {
    let main = "#define OPEN namespace legacy
#define BOTH(N) OPEN { void f(); } namespace N { void f() {} }
BOTH(legacy)
namespace legacy { int z() { return 0; } int keep() { return 0; } }
";
    let policy = "stay legacy::keep\n";
    let run = migrate("wp571-unrelated", main, &[("b.cpp", USER)], policy, LADDERS, None);
    assert_eq!(run.stop(), "refusal_free");
    assert!(run.patch.contains("+namespace acme { int z()"), "{}", run.patch);
    assert!(!run.patch.contains("+#define"), "{}", run.patch);
    assert_eq!(run.side("movers").len(), 1);
    assert_eq!(run.side("stayers").len(), 2);
    run.sides_agree();
    let [("legacy::f()", Some(pin))] = run.splits("direct")[..] else {
        panic!("{:?}", run.summary)
    };
    assert!(run.side("stayers").contains(&Digest::from_hex(pin).unwrap()));
}

/// More entities are split than a reader lists. The listed ones are pinned
/// first and the next image names the rest. Its reader takes the pre-image
/// from the parse saved for the first image, and has its stale rows still.
#[test]
#[cfg(target_os = "linux")]
fn wp571_the_next_image_names_the_unlisted_movers() {
    let hundred =
        |text: &str| -> String { (0..100).map(|n| text.replace('#', &n.to_string())).collect() };
    let mut main = format!(
        "#define OPEN namespace legacy\n#define BOTH(N) OPEN {{ {}}} namespace N {{ {}}}\nBOTH(legacy)\n",
        hundred("void f#(); "),
        hundred("void f#() {} "),
    );
    for i in 0..5 {
        write!(
            main,
            "#define ALSO{i}(N) namespace legacy {{ void g{i}(); }} namespace N {{ void g{i}() {{}} }}\nALSO{i}(legacy)\n"
        )
        .unwrap();
    }
    main += "int main() { legacy::g0(); }\n";
    let run = migrate("wp571-many", &main, &[], "", LADDERS, None);
    assert_eq!(run.stop(), "base_verified");
    assert!(run.patch.is_empty() && run.side("movers").is_empty());
    run.sides_agree();
    let [first, second, _] = rows(&run.summary, "judge_passes") else {
        panic!("{:?}", run.summary)
    };
    let ladders = get_field(&rows(&run.summary, "rounds")[0], "site_ladders").unwrap();
    let [listed, rest, last] = rows(ladders, "blame") else { panic!("{ladders:?}") };
    assert_eq!(rows(listed, "refutations").len(), 64);
    assert!(!rows(rest, "refutations").is_empty());
    assert!(rows(last, "refutations").is_empty());
    let id = |v, name| Digest::from_hex(get_str(v, name).unwrap()).unwrap();
    let store = Store::open(&run.root.join("store"), Access::Shared).unwrap();
    for (pass, cached) in [(first, false), (second, true)] {
        let round = get_u64(pass, "verify_round").unwrap();
        let plan = id(&run.summary, "plan");
        let bytes = store.latest_run_of_round(&plan, Phase::Verify, round).unwrap().unwrap();
        let record = RunRecord::from_bytes(&bytes).unwrap();
        let [job] = record.jobs.as_slice() else { panic!("{record:?}") };
        assert_eq!(job.verify.unwrap().pre_cached, cached, "{job:?}");
    }
}

/// Both openings can be written, so both halves move together.
#[test]
fn wp571_two_eligible_definitions_move_together() {
    let main = "#define OPEN namespace legacy
#define BOTH OPEN { void f(); } namespace legacy { void f() {} }
BOTH
";
    let run = migrate("wp571-both", main, &[("b.cpp", USER)], "", LADDERS, None);
    assert_eq!(run.stop(), "refusal_free");
    assert_eq!(run.patch.matches("namespace acme").count(), 3, "{}", run.patch);
    assert!(run.declared.as_ref().unwrap().kept().is_empty(), "{:?}", run.declared);
    assert!(run.side("stayers").is_empty(), "{:?}", run.summary);
    assert!(run.splits("direct").is_empty(), "{:?}", run.summary);
}

/// Verify also counts what stays by design: here an unnamed object, a
/// `using enum` and its enumerators. None of them is a mover.
#[test]
fn wp571_a_stale_row_of_a_stayer_refutes_nothing() {
    let main = "namespace legacy { void f(); }
namespace legacy { void f() {} }
#define KEEP namespace legacy { static union { int a; int b; }; int k() { return a; } } extern const char *const s;
KEEP
#define STR(...) __VA_ARGS__ const char *t = #__VA_ARGS__;
STR(namespace legacy { enum class E { p }; using enum E; inline int z = 0; })
";
    let run = migrate("wp571-using-enum", main, &[("b.cpp", USER)], "", LADDERS, None);
    assert_eq!(run.stop(), "refusal_free");
    assert!(run.patch.contains("+namespace acme { void f(); }"), "{}", run.patch);
    assert!(run.splits("direct").is_empty(), "{:?}", run.summary);
    let [round] = rows(&run.summary, "rounds") else { panic!("{:?}", run.summary) };
    // The reader has a stale row, so it stays without a verdict.
    let publication = get_field(round, "publication").unwrap();
    assert_eq!(get_u64(publication, "unverified"), Some(1), "{publication:?}");
}

/// One file's block stays and the other's moves with the same declaration
/// in it. The declaration has no name, so nothing is split, and the gate
/// lets these images through as before.
#[test]
fn wp571_nameless_declarations_may_split() {
    let dep = ("dep/d.h", "namespace legacy { inline int d() { return 0; } }\n#define DEP() d()\n");
    for (name, declaration) in [
        ("assert", "static_assert(true);"),
        ("asm", "asm(\"\");"),
        ("directive", "using namespace in;"),
    ] {
        let inner = "namespace legacy { namespace in {} }\n";
        let main = format!(
            "#include \"dep/d.h\"\n{inner}namespace legacy {{ int f() {{ return DEP(); }} {declaration} }}\nint main() {{ return 0; }}\n"
        );
        let other =
            format!("{inner}namespace legacy {{ {declaration} int g() {{ return 0; }} }}\n");
        let extra = [("b.cpp", other.as_str()), dep];
        let run = migrate(&format!("wp571-split-{name}"), &main, &extra, "", LADDERS, None);
        assert_eq!(run.stop(), "refusal_free", "{name}: {:?}", run.summary);
        assert!(run.splits("direct").is_empty(), "{name}: {:?}", run.summary);
        let moved = format!("+namespace acme {{ {declaration} int g()");
        assert!(run.patch.contains(&moved), "{name}: {}", run.patch);
        assert!(!run.patch.contains("-namespace legacy { int f()"), "{name}: {}", run.patch);
    }
}

/// The key verify records for a TU-local entity does not hold its file. A
/// `direct` row is joined to the reader's own mover. A `kept_via` row can
/// come from another file's stayer of the same key.
#[test]
fn wp571_an_entity_local_to_a_file() {
    let main = format!(
        "{OPEN}{WRAP}#define BOTH(N) OPEN {{ static int f(); }} namespace N {{ static int f() {{ return 0; }} }}
BOTH(legacy)
int main() {{ return legacy::f(); }}
"
    );
    let other = "namespace legacy { static int f(); }
namespace legacy { static int f() { return 0; } }
int g() { return legacy::f(); }
";
    let run = migrate("wp571-local", &main, &[("b.cpp", other)], "", LADDERS, None);
    assert!(!run.patch.contains("+#define"), "{}", run.patch);
    assert!(run.patch.contains("+int g() { return acme::f(); }"), "{}", run.patch);
    let [("legacy::f()", Some(_))] = run.splits("direct")[..] else { panic!("{:?}", run.summary) };

    let reads = "#include \"dep/d.h\"
namespace legacy { static int f() { return 1; } }
int g() { return DEP(); }
";
    let main = "namespace legacy { static int f() { return 0; } }
int main() { return legacy::f(); }
";
    let extra = [("b.cpp", reads), ("dep/d.h", "#define DEP() legacy::f()\n")];
    let run = migrate("wp571-local-twin", main, &extra, "", LADDERS, None);
    assert_eq!(run.stop(), "refusal_free");
    assert!(run.patch.contains("+int main() { return acme::f(); }"), "{}", run.patch);
    assert!(run.splits("direct").is_empty(), "{:?}", run.summary);
}

/// The definition is in a file no edit can touch, written there or by a
/// macro from there. Its unit is a dependency (S1), so the plan holds the
/// owned declarations and no image needs refuting.
#[test]
fn wp571_a_read_only_definition_holds_the_owned_declaration() {
    for (name, header, uses) in [
        ("written", "namespace legacy { void f() {} }\n", ""),
        ("argument", "#define DEFINE(N) namespace N { void f() {} }\n", "DEFINE(legacy)\n"),
    ] {
        let main = format!("{OPEN}OPEN {{ void f(); }}\n#include \"dep/defs.h\"\n{uses}");
        let extra = [("b.cpp", USER), ("dep/defs.h", header)];
        let run = migrate(&format!("wp571-readonly-{name}"), &main, &extra, "", LADDERS, None);
        assert_eq!(run.stop(), "base_verified", "{name}");
        assert!(
            run.patch.is_empty() && run.splits("direct").is_empty(),
            "{name}: {:?}",
            run.summary
        );
        assert_eq!(run.side("stayers").len(), 1);
        run.sides_agree();
        let [round] = rows(&run.summary, "rounds") else { panic!("{:?}", run.summary) };
        assert_eq!(get_u64(get_field(round, "site_ladders").unwrap(), "judge_rounds"), Some(1));
        let census = get_field(&run.summary, "stayer_census").unwrap();
        assert_eq!(get_u64(get_field(census, "by_rule").unwrap(), "S1:dependency"), Some(1));
    }
}
