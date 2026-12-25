//! WP-549. The two single-overload readers must agree with the reader
//! calling both. Replay the published image in a fresh verify store.
use super::wp438_judge::run_with_standard;
use super::wp463_ladders::{report, rows};
use super::wp636_stays::{answered, moved, same_value};
use super::*;
use slip_model::{Shard, verdict::VerdictKind};

const READERS: [&str; 3] = ["m.cpp", "second.cpp", "both.cpp"];
const OVERLOADS: &str = r"namespace legacy { inline int choose(int){return 3;} }
namespace legacy { inline int choose(long){return 4;} }
namespace legacy { inline int other(){return 4;} }
void check(const char*, int);
#define APPLY(v) check(#v, v)
#define CALL(x) APPLY(legacy::choose(x))
#define NEST(x) CALL(x)
";
const FIRST: &str = "void first(){ CALL(1); }\n";
const SECOND: &str = "void second(){ CALL(1L); }\n";
/// What stays when the judged control has rejected an image for `both.cpp`.
const STAYS: &str = "refused_name: legacy::choose(int); refused_name: legacy::choose(long)";

/// The control goes on with `STAYS` and publishes `other` alone. The three
/// readers, called one after the other, sum up to `value` before and after.
fn published_without_the_overloads(root: &Path, summary: &Value, standard: &str, value: i32) {
    let files: Vec<_> = rows(summary, "changed_files")
        .iter()
        .map(|file| file.as_str().unwrap().rsplit_once('/').unwrap().1)
        .collect();
    assert_eq!((files, moved(summary)), (vec!["def.h"], 1), "{standard}");
    let caller = "int sum;\nvoid check(const char *, int v) { sum += v; }\n\
                  void first();\nvoid second();\nvoid both();\n\
                  int main() { first(); second(); both(); return sum; }\n";
    fs::write(root.join("src/caller.cpp"), caller).unwrap();
    same_value(standard, root, summary, value);
}

fn run(root: &Path, header: &str, readers: [&str; 3]) -> Value {
    let summary = migrate(root, header, readers, "--site-ladders", "c++20");
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    assert!(rows(&summary, "frozen_observers").is_empty());
    summary
}

fn migrate(
    root: &Path,
    header: &str,
    [a, b, both]: [&str; 3],
    loop_: &str,
    standard: &str,
) -> Value {
    let inc = "#include \"def.h\"\n";
    let summary = run_with_standard(
        root,
        "12",
        &format!("{inc}#include \"gen.inc\"\n{a}"),
        "",
        &[
            ("def.h", header),
            ("gen.inc", ""),
            ("second.cpp", &format!("{inc}{b}")),
            ("both.cpp", &format!("{inc}{both}")),
        ],
        &[
            loop_,
            "--rebuilt",
            root.join("src/gen.inc").to_str().unwrap(),
            "--declared",
            root.join("declared").to_str().unwrap(),
        ],
        standard,
    );
    assert_eq!(rows(&summary, "units").len(), 3);
    summary
}

fn id(value: &Value, key: &str) -> Digest {
    Digest::from_hex(get_str(value, key).unwrap()).unwrap()
}

fn replay(root: &Path, overlay: Digest) -> Digest {
    let src = root.join("src");
    let store = root.join("verify-store");
    let mut parse = os(&["parse", "-j", "1"]);
    for (flag, path) in [
        ("--db", src.join("compile_commands.json")),
        ("--store", store.clone()),
        ("--owned", src.clone()),
        ("--readonly", src.join("dep")),
    ] {
        parse.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&parse, None);
    assert_eq!(code, 0, "{out}\n{err}");
    let plan = out.lines().find_map(|l| l.strip_prefix("plan ")).unwrap();
    // The ladder may retain a spelling span whose text did not change.
    // A fresh store needs those files' blobs as well as the changed ones.
    {
        let src = Store::open(&root.join("store"), Access::Shared).unwrap();
        let dest = Store::open(&store, Access::Exclusive).unwrap();
        let raw = src.read_object(Object::Overlay, &overlay).unwrap().unwrap();
        for file in Overlay::from_bytes(&raw).unwrap().files {
            dest.publish_blob(&src.read_blob(&file.post.content).unwrap().unwrap()).unwrap();
        }
        dest.publish_object(Object::Overlay, &raw).unwrap();
    }
    let mut verify = os(&[
        "verify",
        "--round",
        "1",
        "-j",
        "1",
        "--plan",
        plan,
        "--overlay",
        &overlay.to_string(),
    ]);
    let output = root.join("verify.json");
    for (flag, path) in
        [("--store", store), ("--declared", root.join("declared")), ("--report", output.clone())]
    {
        verify.extend([flag.into(), path.into()]);
    }
    let (code, stdout, err) = run_slip_env(&verify, None);
    assert_eq!(code, 0, "{stdout}\n{err}");
    let doc = json::parse(&fs::read(output).unwrap()).unwrap();
    assert_eq!(get_str(&doc, "verdict"), Some("verified"));
    assert_eq!(get_u64(doc.get("observers").unwrap(), "verified"), Some(3));
    Digest::from_hex(plan).unwrap()
}

fn reader(store: &Store, plan: Digest, round: u64, summary: &Value, path: &str) -> Shard {
    let observer = id(unit(summary, &format!("/{path}")), "observer");
    let raw = store.read_shard(&plan, Phase::Verify, round, &observer).unwrap().unwrap();
    Shard::from_bytes(&raw).unwrap()
}

fn accepted(root: &Path, summary: &Value, strings: [u64; 3], target: &str) {
    let ladder = report(summary);
    let [first] = rows(ladder, "blame") else { panic!("{ladder:?}") };
    let gate = rows(summary, "rounds")[0].get("publication").unwrap();
    assert_eq!(gate.get("checked"), Some(&Value::Bool(true)));
    assert_eq!(gate.get("verify_round"), first.get("verify_round"));
    assert!(rows(first, "refutations").is_empty());
    assert!(rows(ladder, "pins").is_empty() && rows(ladder, "repairs").is_empty());
    assert_eq!(get_u64(summary, "pins_added"), Some(0));
    let overlay = id(summary, "overlay");
    assert_eq!(overlay, id(first, "overlay"));
    let again = replay(root, overlay);
    let round = get_u64(first, "verify_round").unwrap();
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let verify = Store::open(&root.join("verify-store"), Access::Shared).unwrap();
    let image =
        Overlay::from_bytes(&store.read_object(Object::Overlay, &overlay).unwrap().unwrap())
            .unwrap();
    let header = image.files.iter().position(|f| f.path.ends_with(b"/def.h")).unwrap();
    let bytes = store.read_blob(&image.files[header].post.content).unwrap().unwrap();
    let body = image
        .spellings
        .iter()
        .position(|o| {
            o.file == header as u64 && &bytes[o.lo as usize..o.hi as usize] == target.as_bytes()
        })
        .expect("obligation on edited macro body") as u64;
    for (file, count) in READERS.into_iter().zip(strings) {
        let judged = reader(&store, id(summary, "plan"), round, summary, file);
        let replayed = reader(&verify, again, 1, summary, file);
        assert_eq!(judged.spellings, replayed.spellings, "{file}");
        for shard in [judged, replayed] {
            assert_eq!(shard.binding.unwrap().overlay, Some(overlay));
            assert_eq!(shard.verdict.unwrap().kind, VerdictKind::Verified, "{file}");
            let spelling = shard.spellings.unwrap();
            assert!(spelling.failed.is_empty(), "{file}: {spelling:?}");
            assert!(spelling.held.iter().any(|s| s.first <= body && body < s.first + s.count));
            assert_eq!(
                shard.relaxed.iter().flatten().map(|r| r.strings).sum::<u64>(),
                count,
                "{file}"
            );
        }
    }
}

#[test]
fn wp549_three_readers_agree_on_the_first_judgment_and_on_replay() {
    let root = test_root("wp549-rotate");
    let both = "void both(){ CALL(1L); NEST(1); }\n";
    let result = run(&root, OVERLOADS, [FIRST, SECOND, both]);
    accepted(&root, &result, [1, 1, 2], "::acme::choose");
}

/// `acme::choose` is wrong for one reader, and the original spelling would need
/// a declaration that no run adds here. The ladder loop publishes nothing. The
/// control rejects that image too. Then both overloads stay (WP-787), and
/// `other` moves.
#[test]
fn wp549_one_reader_rebinding_a_nested_call_refutes_the_body_write() {
    // Only this reader sees a better match at the destination. Its other
    // expansion still calls the long overload.
    let both = "namespace acme { inline int choose(short) { return 9; } }
void both(){ CALL(1L); NEST(short(1)); }
";
    for standard in ["c++17", "c++20", "c++23"] {
        for loop_ in ["--site-ladders", "--judged-control"] {
            let root = test_root("wp549-rebound");
            let summary = migrate(&root, OVERLOADS, [FIRST, SECOND, both], loop_, standard);
            if loop_ == "--judged-control" {
                let first = ["both.cpp: finding: Changed"];
                answered(&root, &summary, &first, "refusal_free", &[STAYS]);
                published_without_the_overloads(&root, &summary, standard, 14);
            } else {
                assert_eq!(get_str(&summary, "stop_reason"), Some("base_verified"), "{standard}");
                let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
                assert!(patch.is_empty(), "{patch}");
            }
            assert_eq!(get_u64(&summary, "alias_count"), Some(0));
            only_the_last_reader_is_refuted(&root, &summary);
        }
    }
}

fn only_the_last_reader_is_refuted(root: &Path, summary: &Value) {
    let first = &rows(report(summary), "blame")[0];
    let hit = rows(first, "refutations")
        .iter()
        .find(|r| get_str(r, "reason") == Some("spelling"))
        .unwrap();
    let evidence = hit.get("evidence").unwrap();
    assert_eq!(get_str(evidence, "why"), Some("denotes_other"));
    assert_eq!(get_u64(evidence, "observers"), Some(1));
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let round = get_u64(first, "verify_round").unwrap();
    for file in READERS {
        let shard = reader(&store, id(summary, "plan"), round, summary, file);
        let spelling = shard.spellings.unwrap();
        if file == "both.cpp" {
            let [failure] = spelling.failed.as_slice() else { panic!("{spelling:?}") };
            assert!(failure.name.contains("different selected entity"), "{failure:?}");
            assert!(failure.name.contains("both.cpp:"), "{failure:?}");
            assert_eq!(failure.found, Some(id(evidence, "found")));
            assert!(shard.by_outcome.is_none());
            assert_eq!(shard.verdict.unwrap().kind, VerdictKind::Mismatch);
        } else {
            assert!(spelling.failed.is_empty());
            assert_eq!(shard.verdict.unwrap().kind, VerdictKind::Verified);
        }
    }
}

/// One expansion of the third reader is in a string only, so the comparison
/// has no answer for that reader and names no entity. The other expansion
/// selects `acme::choose(short)` after the edit. The record of the refuted
/// site has to name that function, for the next person who asks for the cause.
/// Without the string the comparison names it itself, under the same key.
/// The control then keeps back all that this reader reads, since the reader's
/// own plan refuses no name there. With the string it refuses one, and only the
/// overloads stay (WP-787).
#[test]
fn wp549_a_refuted_site_names_what_it_selects_beside_an_unanswered_expansion() {
    let short = "namespace acme { inline int choose(short) { return 9; } }\n";
    let string = "#define STR(x) #x\n#define TEXT(x) STR(x)\n\
                  const char *shown() { return TEXT(CALL(1)); }\n";
    let calls = "void both(){ CALL(short(1)); }\n";
    let (one_answer, unanswered) = (format!("{short}{calls}"), format!("{short}{string}{calls}"));
    for standard in ["c++20", "c++23"] {
        for loop_ in ["--site-ladders", "--judged-control"] {
            let at = format!("{standard} {loop_}");
            let programs = [
                (&one_answer, "both.cpp: finding: Changed"),
                (&unanswered, "both.cpp: finding: Changed x2"),
            ];
            let [(plain, _), (found, name)] = programs.map(|(both, first)| {
                let root = test_root("wp549-names");
                let readers = [FIRST, SECOND, both];
                let summary = migrate(&root, OVERLOADS, readers, loop_, standard);
                if loop_ == "--judged-control" {
                    if both == &one_answer {
                        let all = "finding: Changed: all that both.cpp reads: \
                                   legacy::choose(int); legacy::choose(long); legacy::other()";
                        answered(&root, &summary, &[first], "base_verified", &[all]);
                        assert!(rows(&summary, "changed_files").is_empty(), "{at}");
                    } else {
                        answered(&root, &summary, &[first], "refusal_free", &[STAYS]);
                        published_without_the_overloads(&root, &summary, standard, 10);
                    }
                }
                selected_by_the_last_reader(&root, &summary)
            });
            assert!(name.contains("missing or unresolved selection"), "{at}: {name}");
            assert!(name.ends_with("(acme::choose(short))"), "{at}: {name}");
            assert_eq!(found, plain, "{at}: {name}");
        }
    }
}

/// The entity that the first judgment's refutation names, which has to be
/// the one in the summary and in the record of `both.cpp`, with its text.
fn selected_by_the_last_reader(root: &Path, summary: &Value) -> (Digest, String) {
    let first = &rows(report(summary), "blame")[0];
    let spelling = |r: &&Value| get_str(r, "reason") == Some("spelling");
    let hit = rows(first, "refutations").iter().find(spelling).unwrap();
    let evidence = hit.get("evidence").unwrap();
    assert_eq!(get_str(evidence, "why"), Some("denotes_other"));
    let found = id(evidence, "found");
    assert_ne!(found, id(evidence, "key"));
    let same = |r: &Value| get_str(r, "found") == get_str(evidence, "found");
    // The judged control has it with the rejection that a stay answers.
    let stays = report(summary).get("judged_control").map(|control| rows(control, "stays"));
    let of_run = rows(summary, "refutations");
    let named = match stays {
        Some(stays) => {
            assert!(of_run.is_empty(), "{of_run:?}");
            rows(stays[0].get("unpublished").unwrap(), "issues")
        }
        None => of_run,
    };
    assert!(named.iter().any(same), "{summary:?}");
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let round = get_u64(first, "verify_round").unwrap();
    let shard = reader(&store, id(summary, "plan"), round, summary, "both.cpp");
    let spelling = shard.spellings.unwrap();
    let [failure] = spelling.failed.as_slice() else { panic!("{spelling:?}") };
    assert_eq!(failure.found, Some(found), "{failure:?}");
    (found, failure.name.clone())
}

// The stringised value reaches a member template through the predicate
// formatter. The first reader nests the assertion, the second exercises
// plain lvalues, and the third includes both return and non-return forms.
#[test]
fn wp549_matcher_stringisations_hold_across_nested_assertions_and_lambdas() {
    let root = test_root("wp549-matchers");
    let header = matchers::HEADER;
    let nested = r#"struct Test { void body(); };
void Test::body(){
 EXPECT_THAT_ERROR(0, Succeeded());
 EXPECT_NONFATAL_FAILURE(EXPECT_THAT_ERROR(42, Succeeded()), "failed");
 EXPECT_THAT_EXPECTED(Expected<int>(0), Succeeded());
 EXPECT_NONFATAL_FAILURE(EXPECT_THAT_EXPECTED(Expected<int>(42), Succeeded()), "failed");
}
"#;
    let plain = "void plain(){
 Expected<int> x(0);
 EXPECT_THAT_EXPECTED(x, Succeeded());
}
";
    let paths = "void paths() {
  auto parse = [] { return Expected<int>(1); };
  Expected<int> x(0);
  EXPECT_THAT_EXPECTED(x, Succeeded());
  EXPECT_THAT_EXPECTED(parse(), Succeeded());
  ASSERT_THAT_EXPECTED(parse(), Succeeded());
  ASSERT_THAT_ERROR(1, Succeeded());
  auto afterwards = [] { return 0; };
}
";
    let summary = run(&root, header, [nested, plain, paths]);
    accepted(&root, &summary, [4, 1, 4], "::acme::detail::TakeExpected");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    for (name, target) in [
        ("EXPECT_THAT_EXPECTED", "TakeExpected"),
        ("ASSERT_THAT_EXPECTED", "TakeExpected"),
        ("EXPECT_THAT_ERROR", "TakeError"),
        ("ASSERT_THAT_ERROR", "TakeError"),
    ] {
        assert!(
            patch.lines().any(|l| l.starts_with(&format!("+#define {name}("))
                && l.contains(&format!("::acme::detail::{target}"))),
            "{patch}"
        );
    }
}

/// A separate verify has no capture of the run, so it has to ask for both
/// records of the original itself. In `text` the string of a refused step is
/// in a second macro, and in `name` no string changes at all.
#[test]
fn wp549_a_separate_verify_reads_the_macro_bodies_of_the_original() {
    let text = "#define STR(e) #e
#define BODY legacy::g()
#define CHK(e) ((e) ? \"\" : STR(e))
namespace legacy { inline int g() { return 4; } }
static const char *a() { return CHK(BODY == 4); }
";
    let name = "#define CHK(e) ((e) ? 0 : (s = #e, 1))
#define BODY legacy::g()
static const char *s;
namespace legacy { inline int f() { return 3; } inline int g() { return 4; } }
static int a() { return CHK(legacy::f() == 3); }
";
    let reader = |function: &str| {
        format!("#include \"def.h\"\nint {function}() {{ return BODY + (a() ? 1 : 0); }}\n")
    };
    let [main, second, both] = ["first", "second", "both"].map(reader);
    for (tag, header) in [("text", text), ("name", name)] {
        for standard in ["c++17", "c++20", "c++23"] {
            for mode in ["", "--site-ladders", "--judged-control"] {
                let root = test_root(&format!("wp549-separate-{tag}-{standard}{mode}"));
                let declared = root.join("declared");
                let mut options = vec!["--declared", declared.to_str().unwrap()];
                options.extend(Some(mode).filter(|mode| !mode.is_empty()));
                let extra = [("def.h", header), ("second.cpp", &second), ("both.cpp", &both)];
                let summary = run_with_standard(&root, "12", &main, "", &extra, &options, standard);
                assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
                let patch = fs::read_to_string(root.join("final.patch")).unwrap();
                assert!(patch.lines().any(|l| l.starts_with("+#define BODY")), "{patch}");
                replay(&root, id(&summary, "overlay"));
            }
        }
    }
}

#[path = "../../../../tests/common/wp549.rs"]
mod matchers;

fn matcher(label: &str, reader: &str) {
    let root = test_root(label);
    let summary = run(&root, matchers::HEADER, [reader; 3]);
    accepted(&root, &summary, [1; 3], "::acme::detail::TakeExpected");
}

#[test]
fn wp549_nested_argument_preserves_the_matcher_literal() {
    matcher("wp549-nested-argument", matchers::NESTED);
}

#[test]
fn wp549_preceding_lambda_preserves_the_matcher_literal() {
    matcher("wp549-before", matchers::BEFORE);
}

#[test]
fn wp549_return_then_lambda_preserves_the_matcher_literal() {
    matcher("wp549-after", matchers::AFTER);
}

#[test]
fn wp549_plain_lvalue_preserves_the_matcher_literal() {
    matcher("wp549-plain", matchers::PLAIN);
}
