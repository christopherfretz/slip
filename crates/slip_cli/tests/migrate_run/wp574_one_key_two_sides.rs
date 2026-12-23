//! WP-574 (`spec/migrate.md` §2.2, §8.3). One content key on two sides of the
//! plan: asserts, file-scope `asm`, entities and TU-local names, whose copies
//! follow their own places, and using-directives, whose copies are tied. Each
//! image is linked and run by clang and read by the independent verify, in an
//! ordinary run and in a run with site ladders.
use super::*;

/// What stays because it is read-only: the owned code that a macro of it
/// spells cannot be requalified, so the declaration around it stays too.
const DEP: &str = "#pragma once\nnamespace legacy {\n\
    struct B { static constexpr int k() { return 4; } };\nstruct S : B {};\n\
    namespace detail { inline constexpr int inner = 4; }\n\
    namespace n1 { struct E { char c[1]; }; }\n}\n\
    #define DEPK() B::k()\n#define DEPS() S\n\
    namespace legacy { template <class T> int call(const T &t) { return hook(t); } }\n";
const STAY_F: &str = "stay legacy::f\n";
const LADDERS: &[&str] = &["--site-ladders", "--judge-rounds", "10"];

/// A published image and what the independent verify says of it.
struct Image {
    patch: String,
    summary: Value,
    stdout: String,
    /// The verify report's verdict, and what verify printed.
    verdict: String,
    verify: String,
    /// The value `main` returns.
    runs: i32,
}

/// Clang links `tus` and runs the program; the value `main` returns.
fn link_and_run(root: &Path, src: &Path, tus: &[&str], vfs: Option<&Path>) -> i32 {
    let program = root.join(if vfs.is_some() { "after" } else { "before" });
    let mut clang = oracle::oracle().link();
    clang.arg("-std=c++20").arg(format!("-I{}", src.display()));
    if let Some(vfs) = vfs {
        clang.arg("-ivfsoverlay").arg(vfs);
    }
    let out =
        clang.args(tus.iter().map(|tu| src.join(tu))).arg("-o").arg(&program).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    proc::program(&program).status().unwrap().code().unwrap()
}

/// What `slip migrate run` left under `root` for a program that ran `before`.
struct Migrated {
    root: case_scratch::Scratch,
    cdb: PathBuf,
    before: i32,
    /// The exit code, stdout and stderr.
    ended: (i32, String, String),
    summary: Value,
}

/// Links and runs the program, then migrates it.
fn migrate(tag: &str, mode: &[&str], files: &[(&str, &str)], policy: &str) -> Migrated {
    let root = test_root(&format!("wp574-{tag}{}", if mode.is_empty() { "" } else { "-ladders" }));
    let src = root.join("src");
    let dep = src.join("dep");
    fs::create_dir_all(&dep).unwrap();
    fs::write(dep.join("dep.h"), DEP).unwrap();
    for (name, text) in files {
        fs::write(src.join(name), format!("#include \"dep/dep.h\"\n{text}")).unwrap();
    }
    let tus = tus(files);
    let before = link_and_run(&root, &src, &tus, None);
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), &tus);
    let at = |name: &str| root.join(name);
    let summary = at("summary.json");
    fs::write(at("policy"), policy).unwrap();
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    args.extend(os(mode));
    for (flag, path) in [
        ("--db", &cdb),
        ("--owned", &src),
        ("--readonly", &dep),
        ("--store", &at("migrate-store")),
        ("--patch", &at("final.patch")),
        ("--vfs", &at("vfs.json")),
        ("--declared", &at("d.decl")),
        ("--summary", &summary),
        ("--relative-to", &src),
        ("--policy", &at("policy")),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let ended = run_slip_env(&args, Some("1"));
    let summary = json::parse(&fs::read(&summary).unwrap()).unwrap();
    Migrated { root, cdb, before, ended, summary }
}

/// The translation units of `files`.
fn tus<'a>(files: &[(&'a str, &str)]) -> Vec<&'a str> {
    let names = files.iter().map(|(name, _)| *name);
    names.filter(|name| name.strip_suffix(".cpp").is_some()).collect()
}

fn run(tag: &str, mode: &[&str], files: &[(&str, &str)], policy: &str) -> Image {
    let Migrated { root, cdb, before, ended, summary } = migrate(tag, mode, files, policy);
    let (code, stdout, err) = ended;
    assert_eq!(code, 0, "{tag}: {stdout}\n{err}");
    let (src, tus) = (root.join("src"), tus(files));
    let dep = src.join("dep");
    let at = |name: &str| root.join(name);
    let (store, vstore) = (at("migrate-store"), at("verify-store"));
    let (vfs, decl, report) = (at("vfs.json"), at("d.decl"), at("report.json"));
    let patch = fs::read_to_string(at("final.patch")).unwrap();
    let runs = link_and_run(&root, &src, &tus, Some(&vfs));
    assert_eq!(runs, before, "{tag}: {patch}");

    let mut args = os(&["parse", "-j", "1"]);
    for (flag, path) in
        [("--db", &cdb), ("--store", &vstore), ("--owned", &src), ("--readonly", &dep)]
    {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, None);
    assert_eq!(code, 0, "{tag}: parse: {out}\n{err}");
    let plan = out.lines().find_map(|l| l.strip_prefix("plan ")).unwrap().trim().to_owned();
    let overlay = Digest::from_hex(get_str(&summary, "overlay").unwrap()).unwrap();
    wp343_publish_overlay(&store, &vstore, &overlay);
    let units = get_field(&summary, "units").unwrap().as_array().unwrap();
    let ids: Vec<_> = units.iter().map(|unit| get_str(unit, "observer").unwrap()).collect();
    fs::write(at("selection"), ids.join("\n")).unwrap();
    let mut args = os(&["verify", "--round", "1", "-j", "1"]);
    args.extend(["--plan".into(), plan.into(), "--overlay".into(), overlay.to_string().into()]);
    for (flag, path) in [
        ("--store", &vstore),
        ("--declared", &decl),
        ("--harness-selection", &at("selection")),
        ("--report", &report),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert!(matches!(code, 0 | 1), "{tag}: verify: {out}\n{err}");
    let report = json::parse(&fs::read(&report).unwrap()).unwrap();
    let verdict = get_str(&report, "verdict").unwrap().to_owned();
    Image { patch, summary, stdout, verdict, verify: out, runs }
}

/// Both modes of a run.
fn both(tag: &str, files: &[(&str, &str)], policy: &str, check: impl Fn(&Image)) {
    for mode in [&[][..], LADDERS] {
        check(&run(tag, mode, files, policy));
    }
}

/// The readers without a verdict: main file and reasons. The total is the
/// list's length, and the run's line gives it unless it is zero.
fn no_verdict(image: &Image) -> Vec<(String, Vec<String>)> {
    let rows = get_field(&image.summary, "no_verdict").unwrap().as_array().unwrap();
    let total = get_u64(&image.summary, "no_verdict_readers").unwrap();
    assert_eq!(total, rows.len() as u64);
    let line = format!(", {total} reader(s) without a verdict");
    assert_eq!(image.stdout.contains(&line), total > 0, "{}", image.stdout);
    rows.iter()
        .map(|row| {
            let main = Path::new(get_str(row, "main").unwrap()).file_name().unwrap();
            (main.to_string_lossy().into_owned(), strs(row, "reasons"))
        })
        .collect()
}

/// The run's ties and the copies they hold.
fn ties(image: &Image) -> (u64, u64) {
    let ties = get_field(&image.summary, "directive_ties").unwrap();
    (get_u64(ties, "groups").unwrap(), get_u64(ties, "held_copies").unwrap())
}

/// The image is accepted: every reader has a verdict, at the gate and in verify.
fn accepted(image: &Image) {
    assert_eq!(no_verdict(image), [], "{}", image.patch);
    assert_eq!(image.verdict, "verified", "{}\n{}", image.patch, image.verify);
}

/// The lines the patch adds.
fn added(image: &Image) -> Vec<&str> {
    image.patch.lines().filter(|l| l.starts_with('+') && !l.starts_with("+++")).collect()
}

/// A last opening that always moves.
const LAST: &str = "namespace legacy { int elsewhere() { return 0; } }\n";
/// `b.cpp` of a pair: `text` in an opening of its own, then [`LAST`].
fn moving(text: &str) -> String {
    format!("namespace legacy {{ {text} }}\n// apart\n// apart\n{LAST}")
}

/// Asserts and `asm` stay or move by their own place. The reader of the moved
/// copy is listed without a verdict, and the independent verify agrees: the
/// key it reads through the rule is kept too.
#[test]
fn wp574_an_assert_or_asm_on_two_sides_moves_by_its_own_place() {
    for (tag, unit) in [("assert", "static_assert(true);"), ("asm", "asm(\"\");")] {
        let a = format!(
            "namespace legacy {{ int f() {{ return 0; }} {unit} }}\nint main() {{ return 0; }}\n"
        );
        both(tag, &[("a.cpp", &a), ("b.cpp", &moving(unit))], STAY_F, |image| {
            let want = [
                format!("+namespace acme {{ {unit} }}"),
                "+namespace acme { int elsewhere() { return 0; } }".to_owned(),
            ];
            assert_eq!(added(image), want);
            assert_eq!(no_verdict(image), [("b.cpp".to_owned(), vec!["stale".to_owned()])]);
            assert_eq!(image.verdict, "not_verified");
            assert_eq!(get_str(&image.summary, "plan_state"), Some("complete"));
            assert_eq!(ties(image), (0, 0));
        });
    }
}

/// The summary's readers without a verdict, whose total is the list's length.
fn listed(summary: &Value) -> Vec<(String, Vec<String>)> {
    let rows = get_field(summary, "no_verdict").unwrap().as_array().unwrap();
    assert_eq!(get_u64(summary, "no_verdict_readers"), Some(rows.len() as u64));
    let name = |row: &Value| get_str(row, "main").unwrap().rsplit('/').next().unwrap().into();
    rows.iter().map(|row| (name(row), strs(row, "reasons"))).collect()
}

/// Each way a run publishes its image (the ordinary gate, a choice the judge
/// made, the ladders, their second pass) names the reader; a run that publishes
/// nothing has no reader to name.
#[test]
fn wp574_every_way_to_publish_lists_the_reader() {
    let a = "namespace legacy { int f() { return 0; } static_assert(true); }\n";
    let b = moving("static_assert(true);");
    let additional = [("a.cpp", a), ("b.cpp", b.as_str())];
    let routes: [(&str, &str, &[&str]); 4] = [
        ("gate", "0", &[]),
        ("judged", "4", &[]),
        ("ladders", "10", &["--site-ladders"]),
        ("passes", "10", &["--site-ladders", "--passes", "2"]),
    ];
    for (tag, rounds, options) in routes {
        let root = test_root(&format!("wp574-route-{tag}"));
        let source = wp438_judge::SOURCE;
        let summary =
            wp438_judge::run_with_options(&root, rounds, source, STAY_F, &additional, options);
        assert!(get_str(&summary, "overlay").is_some(), "{tag}: {summary:?}");
        assert_eq!(listed(&summary), [("b.cpp".to_owned(), vec!["stale".to_owned()])], "{tag}");
        let round = rounds_of(&summary).last().unwrap();
        let judged = get_u64(round, "m4.rq.cert.post").unwrap_or(0) > 0;
        assert_eq!(judged, tag != "gate", "{tag}: {round:?}");
    }

    let root = test_root("wp574-route-nothing");
    let source = "namespace legacy { int f() { return 0; } }\nint main() { return legacy::f(); }\n";
    let summary = wp438_judge::run_with_options(&root, "0", source, STAY_F, &[], &[]);
    assert_eq!(get_str(&summary, "overlay"), None, "{summary:?}");
    assert_eq!(listed(&summary), []);
}

/// Two passes that each publish an image: the second reads the first's, where the assert
/// has moved already, so only the last comparison, with the original source, names the
/// reader. It does so whether it accepts the second image or replays the passes.
#[test]
fn wp574_the_last_comparison_of_two_passes_lists_the_reader() {
    let template = "namespace legacy { template <class T> int f(T *) { return 0; } }";
    let shared = "#define FUN ::legacy::f\nstatic int use() { return FUN(legacy::h()); }\n";
    let includer = |shadow: &str| {
        format!(
            "{template}\nnamespace legacy {{ inline int *h() {{ return nullptr; }} }}\n\
             namespace sub {{ namespace acme {{{shadow}}}\n#include \"shared.h\"\n}}\n"
        )
    };
    let (gains, other) = (includer(""), includer(" int h(); "));
    let replays = "namespace acme { using S = int; }\n\
                   namespace legacy { struct S; int other() { return 0; } }\n\
                   int main() { return legacy::other(); }\n";
    let stays = "namespace legacy { int stays() { return 0; } static_assert(true); }\n";
    let moves = moving("static_assert(true);");
    // A replay discards the second pass (WP-511).
    for (tag, source, replayed, second) in
        [("gain", gains.as_str(), 0, "banked"), ("replay", replays, 1, "stepped_back")]
    {
        let mut files = vec![("stays.cpp", stays), ("moves.cpp", moves.as_str())];
        if replayed == 0 {
            files.extend([("other.cpp", other.as_str()), ("shared.h", shared)]);
        }
        let root = test_root(&format!("wp574-two-passes-{tag}"));
        let policy = "stay legacy::stays\n";
        // The second pass has something to gain only where the first keeps its pin.
        let options = ["--site-ladders", "--no-old-spelling-aliases", "--passes", "2"];
        let summary = wp438_judge::run_with_options(&root, "5", source, policy, &files, &options);
        let rows = |name| get_field(&summary, name).unwrap().as_array().unwrap();
        let states: Vec<_> = rows("passes").iter().map(|pass| get_str(pass, "state")).collect();
        assert_eq!(states, [Some("banked"), Some(second)], "{tag}");
        assert_eq!(rows("replays").len(), replayed, "{tag}");
        assert_eq!(listed(&summary), [("moves.cpp".to_owned(), vec!["stale".to_owned()])], "{tag}");
    }
}

/// A published image that keeps an old spelling through a named import (WP-511). The
/// import is counted, and its two readers are told apart: the one that also holds the
/// moved assert has no verdict, the other is accepted. Without the import the name
/// stays, and the list is the same.
#[test]
fn wp574_a_published_alias_changes_no_reader_without_a_verdict() {
    let name = "namespace legacy { inline int Name(int) { return 1; } }\n";
    let generated = "int value = legacy::Name(42);";
    let stays = "namespace legacy { int stays() { return 0; } static_assert(true); }\n";
    // A new root in this body would name the macro's parameter.
    let moves = format!(
        "#include \"def.h\"\n#define USE(acme) legacy::Name(42)\nint item = USE(arg);\n{}",
        moving("static_assert(true);")
    );
    let main = "extern int value, item;\nint main() { return value + item; }\n";
    let files = [("stays.cpp", stays), ("moves.cpp", moves.as_str()), ("main.cpp", main)];
    for (tag, off, aliases) in [("alias", false, 1), ("no-alias", true, 0)] {
        let root = test_root(&format!("wp574-{tag}"));
        let policy = "stay legacy::stays\n";
        let summary = wp511_alias::run(&root, name, generated, policy, &files, off);
        assert_eq!(get_u64(&summary, "alias_count"), Some(aliases), "{tag}");
        let ladder = wp463_ladders::report(&summary);
        assert_eq!(wp463_ladders::rows(ladder, "aliases").len() as u64, aliases, "{tag}");
        assert_eq!(listed(&summary), [("moves.cpp".to_owned(), vec!["stale".to_owned()])], "{tag}");
        let ledger = get_field(ladder, "ledger").unwrap();
        for which in ["previous", "best"] {
            let baseline = get_field(ledger, which).unwrap();
            let counts = ["accepted", "no_verdict", "rejected"].map(|n| get_u64(baseline, n));
            assert_eq!(counts, [Some(3), Some(1), Some(0)], "{tag} {which}");
        }
        let tus = ["m.cpp", "stays.cpp", "moves.cpp", "main.cpp"];
        let vfs = root.join("vfs.json");
        assert_eq!(link_and_run(&root, &root.join("src"), &tus, Some(&vfs)), 2, "{tag}");
    }
}

/// The same text and key over types of two sizes: each copy keeps the types of
/// its own unit, so neither assert is checked on the other's.
#[test]
fn wp574_asserts_of_one_key_over_two_types_keep_their_own() {
    let unit = "static_assert(sizeof(T) < 9);";
    let a = format!(
        "namespace legacy {{ namespace {{ struct T {{ int a; }}; }} }}\n// apart\n// apart\n\
         namespace legacy {{ int f() {{ return DEPK(); }} {unit} }}\nint main() {{ return 0; }}\n"
    );
    let b = format!(
        "namespace legacy {{ namespace {{ struct T {{ char a; }}; }} }}\n// apart\n// apart\n{}",
        moving(unit)
    );
    // The ladders withdraw `a.cpp`, whose `f` cannot move, and the plan does not
    // keep the assert beside `f` for it, so it too is without a verdict.
    for (mode, readers) in [(&[][..], &["b.cpp"][..]), (LADDERS, &["a.cpp", "b.cpp"])] {
        let image = run("two-types", mode, &[("a.cpp", &a), ("b.cpp", &b)], "");
        let patch = &image.patch;
        assert!(patch.contains("+namespace acme { namespace { struct T { char a; }; } }"));
        assert!(patch.contains(&format!("+namespace acme {{ {unit} }}")), "{patch}");
        assert!(!patch.contains("a.cpp"), "{patch}");
        let stale = |file: &&str| ((*file).to_owned(), vec!["stale".to_owned()]);
        assert_eq!(no_verdict(&image), readers.iter().map(stale).collect::<Vec<_>>());
    }
}

/// Two copies at one place of one file: an include read in two openings, and two
/// asserts one macro writes. The opening decides, not the place of the text.
#[test]
fn wp574_copies_that_share_their_text_follow_their_openings() {
    let end = format!("// apart\n// apart\n{LAST}int main() {{ return 0; }}\n");
    let include = "\n#include \"x.inc\"\n";
    let a = format!(
        "namespace legacy {{\nint f() {{ return 0; }}{include}}}\n// apart\n// apart\n\
         namespace legacy {{{include}}}\n{end}"
    );
    let x = "static_assert(true);\n";
    let root = |image: &Image| {
        assert_eq!(added(image)[0], "+namespace acme {");
        assert_eq!(no_verdict(image), [("a.cpp".to_owned(), vec!["stale".to_owned()])]);
    };
    both("include", &[("a.cpp", &a), ("x.inc", x)], STAY_F, root);
    let a = format!(
        "#define TWO static_assert(true); static_assert(true);\n\
         namespace legacy {{ int f() {{ return 0; }} TWO }}\n// apart\n// apart\n\
         namespace legacy {{ TWO }}\n{end}"
    );
    both("macro", &[("a.cpp", &a)], STAY_F, |image| {
        assert_eq!(added(image)[0], "+namespace acme { TWO }");
        assert_eq!(no_verdict(image), [("a.cpp".to_owned(), vec!["stale".to_owned()])]);
    });
}

/// No policy asks for the split: a function that argument-dependent lookup must
/// find beside its argument stays, and the assert after it with it. (The ladders move
/// the function and leave an import behind, so there nothing is split.)
#[test]
fn wp574_an_assert_is_split_without_any_policy() {
    let a = "namespace legacy { int hook(const B &) { return 4; } static_assert(true); }\n\
             int main() { return legacy::call(legacy::B()); }\n";
    let files = [("a.cpp", a), ("b.cpp", &moving("static_assert(true);"))];
    let image = run("no-policy", &[], &files, "");
    assert_eq!(image.runs, 4);
    assert_eq!(added(&image)[0], "+namespace acme { static_assert(true); }");
    assert_eq!(no_verdict(&image), [("b.cpp".to_owned(), vec!["stale".to_owned()])]);
    accepted(&run("no-policy", LADDERS, &files, ""));
}

/// Copies of one using-directive are tied: the moving copy is held, named and
/// counted, so no lookup through it changes, and every reader has a verdict.
#[test]
fn wp574_a_directive_on_two_sides_is_tied() {
    let unit = "using namespace detail;";
    let a = format!(
        "namespace legacy {{ int f() {{ return 0; }} {unit} }}\nint main() {{ return 0; }}\n"
    );
    let c = moving(unit).replace("elsewhere", "third");
    let files = [("a.cpp", a.as_str()), ("b.cpp", &moving(unit)), ("c.cpp", &c)];
    both("directive", &files, STAY_F, |image| {
        let want = ["elsewhere", "third"]
            .map(|name| format!("+namespace acme {{ int {name}() {{ return 0; }} }}"));
        assert_eq!(added(image), want);
        assert_eq!(ties(image), (1, 2));
        let row = &get_field(get_field(&image.summary, "directive_ties").unwrap(), "ties")
            .unwrap()
            .as_array()
            .unwrap()[0];
        let file = |at: &Value| {
            Path::new(get_str(at, "file").unwrap())
                .file_name()
                .unwrap()
                .to_string_lossy()
                .into_owned()
        };
        assert_eq!(file(get_field(row, "staying").unwrap()), "a.cpp");
        let held = get_field(row, "held").unwrap().as_array().unwrap();
        assert_eq!(held.iter().map(file).collect::<Vec<_>>(), ["b.cpp", "c.cpp"]);
        accepted(image);
    });
}

/// The user of a tied directive moves away from both copies and is qualified, so
/// it does not fall to the global `E` of another size.
#[test]
fn wp574_the_user_of_a_tied_directive_is_requalified() {
    let a = "struct E { char c[2]; };\n\
         namespace legacy { int f() { return 0; } using namespace n1; }\n// apart\n// apart\n\
         namespace legacy { using namespace n1; }\n// apart\n// apart\n\
         namespace legacy { int user() { return sizeof(E); } }\n\
         int main() { return legacy::user(); }\n";
    both("directive-user", &[("a.cpp", a)], STAY_F, |image| {
        assert_eq!(image.runs, 1);
        let user = "+namespace acme { int user() { return sizeof(::legacy::n1::E); } }";
        assert_eq!(added(image), [user, "+int main() { return acme::user(); }"]);
        assert_eq!(ties(image), (1, 1));
        accepted(image);
    });
}

/// The directive names a namespace that moves. The tie holds both copies where they
/// are, each names the moved namespace, and the user's `E` is still that one. (An
/// ordinary run withdraws the file: only the ladders can add the moved name.)
#[test]
fn wp574_a_tied_directive_can_name_a_moving_namespace() {
    let a = "struct E { char c[2]; };\n\
             namespace legacy { namespace n2 { struct E { char c[1]; }; } }\n// apart\n// apart\n\
             namespace legacy { int f() { return 0; } using namespace n2; }\n// apart\n// apart\n\
             namespace legacy { using namespace n2; }\n// apart\n// apart\n\
             namespace legacy { int user() { return sizeof(E); } }\n\
             int main() { return legacy::user(); }\n";
    let image = run("directive-target", LADDERS, &[("a.cpp", a)], STAY_F);
    assert_eq!(image.runs, 1);
    let held = "+namespace legacy { using namespace ::acme::n2; }";
    let user = "+namespace acme { int user() { return sizeof(::acme::n2::E); } }";
    let lines = added(&image);
    assert!(lines.contains(&held) && lines.contains(&user), "{}", image.patch);
    assert_eq!(ties(&image), (1, 1));
    accepted(&image);
}

/// The fold ties. A copy the ladders withdraw afterwards leaves the other one moved:
/// verify compares what each reader finds, and the withdrawn reader has no verdict.
#[test]
fn wp574_a_withdrawn_copy_ties_nothing() {
    let unit = "using namespace detail;";
    let a = format!(
        "namespace legacy {{ int f() {{ return DEPK(); }} {unit} }}\nint main() {{ return 0; }}\n"
    );
    let files = [("a.cpp", a.as_str()), ("b.cpp", &moving(unit))];
    let tied = run("directive-withdrawn", &[], &files, "");
    assert_eq!(ties(&tied), (1, 1));
    accepted(&tied);
    let image = run("directive-withdrawn", LADDERS, &files, "");
    assert_eq!(added(&image)[0], "+namespace acme { using namespace ::legacy::detail; }");
    assert_eq!(ties(&image), (0, 0));
    assert_eq!(no_verdict(&image), [("a.cpp".to_owned(), vec!["stale".to_owned()])]);
}

/// Another file holds a block no cut can split, so its round refuses. The ordinary run
/// ties once that is settled. The ladders judge the round they fold, and tie at once.
#[test]
fn wp574_a_directive_is_tied_beside_a_refused_block() {
    let unit = "using namespace detail;";
    let a = format!(
        "namespace legacy {{ int f() {{ return DEPK(); }} {unit} }}\nint main() {{ return 0; }}\n"
    );
    let c = "#define TWO int s() { return 0; } int m() { return 0; }\nnamespace legacy { TWO }\n";
    let policy = format!("{STAY_F}stay legacy::s\n");
    let files = [("a.cpp", a.as_str()), ("b.cpp", &moving(unit)), ("c.cpp", c)];
    both("directive-refusal", &files, &policy, |image| {
        assert_eq!(added(image), ["+namespace acme { int elsewhere() { return 0; } }"]);
        assert_eq!(ties(image), (1, 1));
        accepted(image);
    });
}

/// The held copy lies between two movers: it is cut out alone, and both move.
#[test]
fn wp574_a_tied_directive_between_movers_holds_neither() {
    let a = "struct E { char c[2]; };\n\
             namespace legacy { int f() { return 0; } using namespace n1; }\n\
             namespace legacy { int user(); }\nint main() { return legacy::user(); }\n";
    let b = "struct E { char c[2]; };\n\
             namespace legacy { int g() { return 0; } using namespace n1; \
             int user() { return sizeof(E); } }\n";
    both("directive-between", &[("a.cpp", a), ("b.cpp", b)], STAY_F, |image| {
        assert_eq!(image.runs, 1);
        let moved = "+namespace acme { int g() { return 0; } } \
                     namespace legacy { using namespace n1; } \
                     namespace acme { int user() { return sizeof(::legacy::n1::E); } }";
        assert!(added(image).contains(&moved), "{}", image.patch);
        assert_eq!(ties(image), (1, 1));
        accepted(image);
    });
}

/// An entity some of whose copies cannot move stays whole: no image holds its
/// definition on one side and a declaration on the other.
#[test]
fn wp574_an_entity_on_two_sides_stays_whole() {
    let use_g = "int main() { return g(); }\n";
    let cases: [(&str, String, &str, &str); 7] = [
        (
            "function",
            format!("int g();\nnamespace legacy {{ int e() {{ return DEPK(); }} }}\n{use_g}"),
            "int e();",
            "int g() { return legacy::e(); }\n",
        ),
        (
            "function-declared",
            "namespace legacy { int e(int = DEPK()); }\nint main() { return legacy::e(); }\n"
                .to_owned(),
            "int e(int x) { return x; }",
            "",
        ),
        (
            "variable",
            format!("int g();\nnamespace legacy {{ int e = DEPK(); }}\n{use_g}"),
            "extern int e;",
            "int g() { return legacy::e; }\n",
        ),
        (
            "class",
            "namespace legacy { struct C { int m(); int a[DEPK()]; }; int C::m() { return 4; } }\n\
             int main() { return legacy::C().m(); }\n"
                .to_owned(),
            "struct C; int g(C *);",
            "",
        ),
        (
            "template",
            format!(
                "int g();\nnamespace legacy {{ template <class T> int e(T) {{ return DEPK(); }} \
                 template int e(int); }}\n{use_g}"
            ),
            "template <class T> int e(T); extern template int e(int);",
            "int g() { return legacy::e(0); }\n",
        ),
        (
            "friend",
            format!("int g();\nnamespace legacy {{ int e(int) {{ return DEPK(); }} }}\n{use_g}"),
            "struct F { friend int e(int); }; int e(int);",
            "int g() { return legacy::e(0); }\n",
        ),
        (
            "alias",
            "namespace legacy { using T = DEPS(); }\nint main() { return 0; }\n".to_owned(),
            "using T = S;",
            "",
        ),
    ];
    for (tag, a, declares, user) in cases {
        let b = moving(declares) + user;
        both(tag, &[("a.cpp", &a), ("b.cpp", &b)], "", |image| {
            assert_eq!(
                added(image),
                ["+namespace acme { int elsewhere() { return 0; } }"],
                "{tag}: {}",
                image.patch
            );
            assert_eq!(ties(image), (0, 0), "{tag}");
            accepted(image);
        });
    }
}

/// Two TU-local functions of one name are two entities: one stays, the other
/// moves, and the program calls its own. Verify reads one key on both sides,
/// so the moved one's reader has no verdict.
#[test]
fn wp574_tu_local_functions_of_one_name_are_two_entities() {
    let a = "namespace legacy { static int e() { return DEPK(); } }\nint g();\n\
             int main() { return legacy::e() + g(); }\n";
    let b = "namespace legacy { static int e() { return 3; } int h() { return e(); } }\n\
             int g() { return legacy::h(); }\n";
    both("tu-local", &[("a.cpp", a), ("b.cpp", b)], "", |image| {
        assert_eq!(image.runs, 7);
        let moved = "+namespace acme { static int e() { return 3; } int h() { return e(); } }";
        assert_eq!(added(image)[0], moved);
        assert_eq!(no_verdict(image), [("b.cpp".to_owned(), vec!["stale".to_owned()])]);
        assert_eq!(image.verdict, "not_verified");
    });
}

mod wp574_tied_overload;
mod wp574_ties;
#[path = "zz_wp574_tie_c_linkage.rs"]
mod zz_wp574_tie_c_linkage;
