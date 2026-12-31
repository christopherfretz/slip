//! WP-897 (`docs/wp/WP-897.md`, `spec/landed/migrate/WP-897.md`): the prefix
//! before a paste in a macro body. An expansion with an empty right operand
//! leaves the body's own token as the name; it is a landing like the pasted
//! ones, and verify counts it as an answer. A whole name in a body that only an
//! unrecorded copy refused is written in the judged search. Each program returns
//! 0 from the sources and from each published image, with every compiler
//! [`same_value`] runs.
use std::collections::BTreeMap;

use slip_model::Shard;

use super::one_pass::ONE_PASS;
use super::wp463_ladders::{report, rows};
use super::wp636_stays::same_value;
use super::*;

const STANDARDS: [&str; 2] = ["c++17", "c++23"];
const POLICY: &str = "stay app::tok::Kind\n";

/// The files of a program: path and text.
type Files = Vec<(&'static str, String)>;

struct Ran {
    root: PathBuf,
    _kept: Option<case_scratch::Scratch>,
    summary: Value,
}

/// What a run ends with.
#[derive(Debug, PartialEq)]
struct End<'a> {
    stop: &'a str,
    stayers: Vec<&'a str>,
    plans: usize,
    judgments: u64,
}

/// One claim at a place in a replacement list, in one plan of one reader.
#[derive(Debug)]
struct Site {
    round: u64,
    stance: String,
    notes: Vec<String>,
}

/// One run of the judged engine from `app` to `lib`.
fn run(tag: &str, files: &Files, policy: &str, standard: &str) -> Ran {
    run_in(ONE_PASS, tag, files, policy, standard)
}

/// [`run`] in the mode that the options `mode` ask for. The files below `dep/` are
/// read-only.
fn run_in(mode: &[&str], tag: &str, files: &Files, policy: &str, standard: &str) -> Ran {
    let root = test_root(&format!("body-prefix{}-{tag}-{standard}", mode.concat()));
    let src = root.join("src");
    fs::create_dir_all(src.join("dep")).unwrap();
    for (path, text) in files {
        fs::write(src.join(path), text).unwrap();
    }
    let units: Vec<_> = files.iter().map(|f| f.0).filter(|f| f.contains(".cpp")).collect();
    let cdb = write_cdb_standard(&src, oracle::oracle().as_command_word(), &units, standard);
    fs::write(root.join("policy"), policy).unwrap();
    let mut command = proc::program(slip_bin());
    command.args(["migrate", "run", "--from", "app", "--to", "lib", "-j", "1"]);
    command.args(one_pass::given(&os(mode))).args(["--judge-rounds", "40"]);
    for (flag, path) in [
        ("--db", cdb),
        ("--owned", src.clone()),
        ("--readonly", src.join("dep")),
        ("--policy", root.join("policy")),
        ("--store", root.join("store")),
        ("--summary", root.join("summary.json")),
        ("--relative-to", src),
        ("--patch", root.join("final.patch")),
    ] {
        command.arg(flag).arg(path);
    }
    back_out::add_to(&mut command);
    command.env("SLIP_HARNESS", "1");
    let out = command.output().unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{said}\n{}", String::from_utf8_lossy(&out.stderr));
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    same_value(standard, &root, &summary, 0);
    Ran { root: root.to_path_buf(), _kept: Some(root), summary }
}

impl Ran {
    fn end(&self) -> End<'_> {
        let census = get_field(&self.summary, "stayer_census").unwrap();
        let mut stayers: Vec<_> =
            rows(census, "rows").iter().map(|row| get_str(row, "name").unwrap()).collect();
        stayers.sort_unstable();
        End {
            stop: get_str(&self.summary, "stop_reason").unwrap(),
            stayers,
            plans: 1 + rows(report(&self.summary), "replans").len(),
            judgments: get_u64(report(&self.summary), "judge_rounds").unwrap(),
        }
    }

    /// What each step after a refused image kept back, and why.
    fn stays(&self) -> Vec<(&str, &str)> {
        let search = get_field(report(&self.summary), "judged_control").unwrap();
        let units = rows(search, "stays").iter().flat_map(|stay| rows(stay, "units"));
        let mut all: Vec<_> =
            units.map(|u| (get_str(u, "name").unwrap(), get_str(u, "reason").unwrap())).collect();
        all.sort_unstable();
        all
    }

    fn patch(&self) -> String {
        fs::read_to_string(self.root.join("final.patch")).unwrap_or_default()
    }

    /// Every plan's shards, with the plan's round.
    fn shards(&self) -> Vec<(u64, Shard)> {
        let store = Store::open(&self.root.join("store"), Access::Shared).unwrap();
        let plan = Digest::from_hex(get_str(&self.summary, "plan").unwrap()).unwrap();
        let units = rows(&self.summary, "units").iter();
        let observers: Vec<_> =
            units.map(|u| Digest::from_hex(get_str(u, "observer").unwrap()).unwrap()).collect();
        let mut all = Vec::new();
        for round in 0..64 {
            for observer in &observers {
                if let Some(bytes) = store.read_shard(&plan, Phase::Map, round, observer).unwrap() {
                    all.push((round, Shard::from_bytes(&bytes).unwrap()));
                }
            }
        }
        all
    }

    /// The claims of tier 2 in every plan.
    fn sites(&self) -> Vec<Site> {
        let mut all = Vec::new();
        for (round, shard) in self.shards() {
            let Some(edits) = &shard.edits else { continue };
            for claim in edits.claims.iter().filter(|c| c.tiers & 4 != 0) {
                let notes = claim.notes.iter();
                all.push(Site {
                    round,
                    stance: format!("{:?}", claim.stance),
                    notes: notes.map(|n| String::from_utf8_lossy(n).into_owned()).collect(),
                });
            }
        }
        all
    }

    /// The notes of the tier-2 claims with the stance `stance` in the first
    /// plan, each once.
    fn notes(&self, stance: &str) -> Vec<String> {
        let sites = self.sites();
        let first = sites.iter().map(|s| s.round).min();
        let of = sites.iter().filter(|s| Some(s.round) == first && s.stance == stance);
        let mut all: Vec<_> = of.flat_map(|s| s.notes.clone()).collect();
        all.sort_unstable();
        all.dedup();
        all
    }

    /// The counters of head sites, without the prefix, of a run of one plan.
    fn heads(&self) -> Vec<(String, u64)> {
        let mut all = BTreeMap::new();
        for (_, shard) in self.shards() {
            for c in shard.counters.iter().filter(|c| c.value > 0) {
                if let Some(name) = c.name.strip_prefix("m4.rq.head.") {
                    *all.entry(name.to_owned()).or_default() += c.value;
                }
            }
        }
        all.into_iter().collect()
    }
}

const LIB: &str = "namespace lib { namespace tok { struct Present {}; } }\n";
const KEYS: &str = "KEY(a)\nKEY(b)\n";
const BODY: &str = "#define KEY(NAME) add(tok::kw_ ## NAME);\n";
const MAIN: &str = "#include \"dep/lib.h\"
namespace app {
namespace tok { enum Kind { kw_a, kw_b }; }
struct Table { int n = 0; void add(tok::Kind k) { n += k; } int fill(); };
inline int other() { return 0; }
}
int app::Table::fill() {
#define KEY(NAME) add(tok::kw_ ## NAME);
#include \"keys.def\"
  return n - 1;
}
int main() { return app::Table().fill() + app::other(); }
";

/// `MAIN` with each of `edits` made once.
fn main_with(edits: &[(&str, &str)]) -> String {
    edits.iter().fold(MAIN.to_owned(), |text, (from, to)| {
        assert_eq!(text.matches(from).count(), 1, "{from}");
        text.replace(from, to)
    })
}

/// A program: `main`, the read-only header, the list of keys, and two files that
/// have nothing to do with them, whose names move whatever `main` holds.
fn program(keys: &str, main: String) -> Files {
    let free = "#pragma once\nnamespace app { struct Free { int v = 0; }; int free_one(Free); }\n";
    vec![
        ("dep/lib.h", LIB.to_owned()),
        ("keys.def", keys.to_owned()),
        ("main.cpp", main),
        ("free.h", free.to_owned()),
        ("free.cpp", "#include \"free.h\"\nint app::free_one(Free f) { return f.v; }\n".to_owned()),
    ]
}

/// The image of `ran` is published with `Table` in `lib` and the prefix in the
/// body, in one plan; only `stayers` stay, and nothing was refused.
fn published(tag: &str, ran: &Ran, stayers: &[&str]) {
    let want = End { stop: "refusal_free", stayers: stayers.to_vec(), plans: 1, judgments: 1 };
    assert_eq!(ran.end(), want, "{tag}");
    assert_eq!(ran.notes("Refuse"), [""; 0], "{tag}");
    assert!(ran.patch().contains("::app::tok::"), "{tag}: {}", ran.patch());
}

/// The body in `main.cpp` is refused with `notes`, and `stayers` stay. Of its file
/// only `other()` can move; the names of the other files still do.
fn held(tag: &str, ran: &Ran, notes: &[&str], stayers: &[&str]) {
    let want = End { stop: "refusal_free", stayers: stayers.to_vec(), plans: 2, judgments: 2 };
    assert_eq!(ran.end(), want, "{tag}");
    assert_eq!(ran.notes("Refuse"), notes, "{tag}");
    let patch = ran.patch();
    assert!(patch.contains("free.h"), "{tag}: {patch}");
    let rest = !stayers.contains(&"app::other()");
    assert_eq!(patch.contains("main.cpp"), rest, "{tag}: {patch}");
    assert!(!patch.contains("::app::tok::"), "{tag}: {patch}");
}

const KIND: &str = "enum Kind { kw_a, kw_b };";
/// The keys, and one with an empty operand: the name is the body's `kw_`.
const EMPTY: &str = "KEY(a)\nKEY(b)\nKEY()\n";
const WITH_EMPTY: &str = "enum Kind { kw_a, kw_b, kw_ = 0 };";
const HELD: [&str; 3] = ["app::Table", "app::other()", "app::tok::Kind"];
/// What stays where the refused name holds what it names, and the rest of its file
/// moves (WP-898).
const NAMED: [&str; 2] = ["app::Table", "app::tok::Kind"];
const ADD: &str = "void add(tok::Kind k) { n += k; }";

/// The shapes whose copies are all landings, or are dropped, were written before
/// and are (`spec/landed/migrate/WP-897.md` §4): no claim has the note.
#[test]
fn wp897_a_body_with_every_copy_recorded_is_written_as_before() {
    let end = "  return n - 1;\n";
    let macros = |more: &str| main_with(&[(BODY, &format!("{BODY}{more}\n"))]);
    let whole = main_with(&[
        ("int fill(); };", "int fill(); int more(); };"),
        ("return app::Table().fill()", "return app::Table().fill() + app::Table().more()"),
    ]);
    let (head, rest) = whole.split_once("int app::Table::fill()").unwrap();
    let mut two_units =
        program(KEYS, format!("#include \"table.h\"\nint app::Table::fill(){rest}"));
    two_units.push(("table.h", format!("#pragma once\n{head}")));
    two_units.push((
        "more.cpp",
        format!(
            "#include \"table.h\"\nint app::Table::more() {{\n{BODY}#include \"keys.def\"\n{end}}}\n"
        ),
    ));
    let programs = [
        ("plain", program(KEYS, MAIN.to_owned())),
        ("wrap", program("KEY(a)\nWRAP(b)\n", macros("#define WRAP(NAME) KEY(NAME)"))),
        (
            "prefix",
            program(
                "KEY(a)\nPRE(b)\n",
                main_with(&[
                    (KIND, "enum Kind { kw_a, kw_kwb };"),
                    (BODY, &format!("{BODY}#define PRE(NAME) KEY(kw ## NAME)\n")),
                ]),
            ),
        ),
        ("two-units", two_units),
        (
            "twice",
            program(
                KEYS,
                main_with(&[(end, &format!("#define TWICE(x) x x\n  TWICE(KEY(a))\n{end}"))]),
            ),
        ),
        (
            "dropped",
            program(KEYS, main_with(&[(end, &format!("#define DROP(x)\n  DROP(KEY(a))\n{end}"))])),
        ),
        (
            "string",
            program(
                KEYS,
                main_with(&[
                    (
                        ADD,
                        "void add(const char *s, tok::Kind k) { n += s[0] == 'a' + k ? int(k) : 9; }",
                    ),
                    (BODY, "#define KEY(NAME) add(#NAME, tok::kw_ ## NAME);\n"),
                ]),
            ),
        ),
    ];
    for (tag, files) in &programs {
        for standard in STANDARDS {
            let ran = run(tag, files, POLICY, standard);
            published(tag, &ran, &["app::tok::Kind"]);
            assert_eq!(ran.notes("Replace"), [""; 0], "{tag}");
            assert!(ran.patch().contains("::app::tok::kw_ ## NAME"), "{tag}: {}", ran.patch());
        }
    }
}

/// `KEY()` names the enumerator `kw_`, the body's own token
/// (`spec/landed/migrate/WP-897.md` §1): it is a landing of the head like the
/// pasted names, alone or beside them, through another macro, with the argument
/// made a string, from `__VA_ARGS__`, in a template, and with a second paste of
/// the same token in the body. Two enumerations that both stay need one prefix.
/// Without the landing the whole file is held.
#[test]
fn wp897_an_empty_operand_is_a_landing_of_the_head() {
    let empty = |edits: &[(&str, &str)]| main_with(&[&[(KIND, WITH_EMPTY)], edits].concat());
    let wrapped = format!("{BODY}#define WRAP(X) KEY(X)\n#define TWICE(x) x x\nTWICE(KEY())\n");
    let programs = [
        ("empty", program(EMPTY, empty(&[]))),
        ("empty-alone", program("KEY()\n", main_with(&[(KIND, "enum Kind { kw_ = 1 };")]))),
        (
            "empty-string",
            program(
                EMPTY,
                empty(&[
                    (ADD, "void add(const char *s, tok::Kind k) { n += *s == 'b' ? int(k) : 0; }"),
                    (BODY, "#define KEY(NAME) add(#NAME, tok::kw_ ## NAME);\n"),
                ]),
            ),
        ),
        ("empty-wrapped", program("KEY(a)\nWRAP(b)\nWRAP()\n", empty(&[(BODY, &wrapped)]))),
        (
            "empty-variadic",
            program(EMPTY, empty(&[(BODY, "#define KEY(...) add(tok::kw_ ## __VA_ARGS__);\n")])),
        ),
        (
            "empty-local",
            program(
                EMPTY,
                empty(&[(
                    BODY,
                    "#define KEY(NAME) \\\n  add(tok::kw_ ## NAME); { int kw_ ## NAME = 0; (void)kw_ ## NAME; }\n",
                )]),
            ),
        ),
        (
            "empty-template",
            program(
                EMPTY,
                empty(&[(
                    "int main() { return ",
                    "template <class T> int late(T t) {
#define ADD(NAME) t.add(app::tok::kw_ ## NAME);
  ADD() ADD(a) return t.n;
}
int main() { return late(app::Table()) + ",
                )]),
            ),
        ),
    ];
    for (tag, files) in &programs {
        for standard in STANDARDS {
            let ran = run(tag, files, POLICY, standard);
            published(tag, &ran, &["app::tok::Kind"]);
            assert_eq!(ran.notes("Replace"), [""; 0], "{tag}");
        }
    }
    let odd = main_with(&[
        (KIND, "enum Kind { kw_a, kw_b }; enum Odd { kw_ };"),
        (ADD, "void add(tok::Kind k) { n += k; } void add(tok::Odd k) { n += k; }"),
    ]);
    let policy = format!("{POLICY}stay app::tok::Odd\n");
    for standard in STANDARDS {
        let ran = run("empty-odd", &program(EMPTY, odd.clone()), &policy, standard);
        published("odd", &ran, &["app::tok::Kind", "app::tok::Odd"]);
    }
}

/// The counters of the head sites of the two programs, in one plan: the empty
/// operand is a third landing, and nothing else changes
/// (`spec/landed/migrate/WP-897.md` §1).
#[test]
fn wp897_the_empty_operand_counts_as_one_landing_more() {
    let count = |tag, files: &Files| run(tag, files, POLICY, "c++17").heads();
    let heads = |landings| {
        [("landings", landings), ("sites", 1), ("written", 1)].map(|(n, v)| (n.to_owned(), v))
    };
    assert_eq!(count("count", &program(KEYS, MAIN.to_owned())), heads(2));
    let empty = program(EMPTY, main_with(&[(KIND, WITH_EMPTY)]));
    assert_eq!(count("count-empty", &empty), heads(3));
}

/// Expansions of one body that need different prefixes refuse it
/// (`family_split`, `spec/landed/migrate/WP-897.md` §1), whether the names are
/// pasted or the body's own token: another enumeration of `tok` that moves, a
/// constant that moves, and a `tok` of another namespace, `other` or the
/// destination.
#[test]
fn wp897_expansions_that_need_different_prefixes_refuse_the_body() {
    let _back_out = one_pass::back_out_by_compiler();
    let odd = |odd: &str| {
        main_with(&[
            (KIND, &format!("{KIND} enum Odd {{ {odd} }};")),
            (ADD, "void add(tok::Kind k) { n += k; } void add(tok::Odd k) { n += k; }"),
        ])
    };
    let scope = |name: &str, tok: &str, key: &str| {
        let used = format!(
            "namespace {name} {{
namespace tok {{ {tok} }}
struct T {{ int n = 0; void add(tok::Kind k) {{ n += k; }} int g() {{ {key} return n; }} }};
}}
int main() {{ return {name}::T().g() + "
        );
        main_with(&[("int main() { return ", &used)])
    };
    let with_odd: &[&str] = &["app::Table", "app::other()", "app::tok::Kind", "app::tok::Odd"];
    let with_const: &[&str] = &["app::Table", "app::other()", "app::tok::Kind", "app::tok::kw_"];
    let constant = main_with(&[(KIND, "enum Kind { kw_a, kw_b }; const Kind kw_ = kw_a;")]);
    let zero = "enum Kind { kw_ };";
    for (tag, files, stayers) in [
        ("odd-pasted", program("KEY(a)\nKEY(b)\nKEY(c)\n", odd("kw_c")), with_odd),
        ("odd-empty", program(EMPTY, odd("kw_")), with_odd),
        ("constant", program(EMPTY, constant), with_const),
        ("scope-pasted", program(KEYS, scope("other", KIND, "KEY(a)")), &HELD),
        ("scope-empty", program(KEYS, scope("other", zero, "KEY()")), &HELD),
        ("scope-lib", program(KEYS, scope("lib", zero, "KEY()")), &HELD),
    ] {
        for standard in STANDARDS {
            let ran = run(tag, &files, POLICY, standard);
            held(tag, &ran, &["cause family_split"], stayers);
        }
    }
}

/// A body token of another macro is no token of the head's definition
/// (`spec/landed/migrate/WP-897.md` §1). `kw_` is token 12 of `E`, and token 12
/// of `KEY`, which holds the head, is the left operand of a paste of its own by
/// chance only. Taken as a landing, the head would have the wrong carrier, and
/// the gate would refuse the image (`gate_files`). It is not written: a reader
/// refuses the image at the pasted name, and what that names stays (WP-898).
#[test]
fn wp897_a_token_of_another_macro_is_no_landing_of_this_head() {
    let _back_out = one_pass::back_out_by_compiler();
    let body = "  int zz = 0;
#define P
#define E(NAME) P P P P P P P P P P P P kw_ ## NAME
#define KEY(NAME) add(tok::E(NAME)); n += z ## z;
";
    let main = main_with(&[
        (KIND, "enum Kind { kw_ = 0 };"),
        (BODY, body),
        ("  return n - 1;\n", "  return n;\n"),
    ]);
    for standard in STANDARDS {
        let ran = run("other-macro", &program("KEY()\nKEY()\n", main.clone()), POLICY, standard);
        held("other-macro", &ran, &[], &NAMED);
        assert_eq!(ran.stays(), [("app::Table", "refuted_name")]);
    }
}

/// A head keeps the refusal `use_unrecorded` in the judged search too
/// (`spec/landed/migrate/WP-897.md` §2, §3): a copy in an attribute that the
/// front end does not know is no name, and verify cannot count its expansion.
/// The same for an empty operand that is not the right one of two: the results
/// of the expansions end at different operands. Written, each would fail the
/// gate.
#[test]
fn wp897_a_head_with_a_copy_that_is_no_landing_stays_refused() {
    let _back_out = one_pass::back_out_by_compiler();
    let attribute = "  [[vendor::x(KEY(a))]] int y = 0;\n  return n - 1 + y;\n";
    let cases = [
        ("attribute", KEYS, main_with(&[("  return n - 1;\n", attribute)])),
        (
            "right",
            EMPTY,
            main_with(&[
                (KIND, "enum Kind { a_kw, b_kw, _kw = 0 };"),
                (BODY, "#define KEY(NAME) add(tok::NAME ## _kw);\n"),
            ]),
        ),
        (
            "three",
            "KEY(a,)\nKEY(,b)\nKEY(,)\n",
            main_with(&[
                (KIND, WITH_EMPTY),
                (BODY, "#define KEY(NAME, MORE) add(tok::kw_ ## NAME ## MORE);\n"),
            ]),
        ),
        (
            "optional",
            "KEY(a, 1)\nKEY(b, 1)\nKEY(b)\n",
            main_with(&[
                (KIND, WITH_EMPTY),
                (BODY, "#define KEY(NAME, ...) add(tok::kw_ ## __VA_OPT__(NAME));\n"),
            ]),
        ),
    ];
    for (tag, keys, main) in cases {
        for standard in STANDARDS {
            let ran = run(tag, &program(keys, main.clone()), POLICY, standard);
            // An error at a pasted name is put on the one name refused there, and holds
            // what that name was found to name. The attribute has another error.
            let (stayers, stays) = match tag {
                "attribute" => (&HELD[..], &[("app::Table", "file"), ("app::other()", "file")][..]),
                _ => (&NAMED[..], &[("app::Table", "refuted_name")][..]),
            };
            held(tag, &ran, &["cause use_unrecorded"], stayers);
            assert_eq!(ran.stays(), stays, "{tag}");
        }
    }
}

/// A whole name in a body whose one unrecorded copy is in an attribute that the
/// front end does not know is written, with the note, and the judges take the
/// image (`spec/landed/migrate/WP-897.md` §2); the same where the attribute is
/// in a namespace with a `tok` of its own, for the compiler reads no name there.
#[test]
fn wp897_a_whole_name_with_an_unrecorded_copy_is_offered() {
    let table = "namespace app {
namespace tok { enum Kind { kw_a }; }
struct Table { int n = 0; int fill() { return n; } };
inline int other() { return 0; }
}
";
    let class = format!(
        "#include \"dep/lib.h\"
{table}#define W app::Table
[[vendor::a(W), vendor::b]] int y = 0;
[[vendor::c]] int g([[vendor::x(W, 1)]] W t) {{ return t.fill(); }}
int main() {{ return g(W()) + y + app::other() + app::tok::kw_a; }}
"
    );
    let value = main_with(&[
        (BODY, "#define K tok::kw_b\n  add(K);\n"),
        ("#include \"keys.def\"\n", ""),
        (
            "int main() {",
            "namespace other {
namespace tok { enum Kind { kw_b = 7 }; }
[[vendor::x(K)]] int y = 0;
}
int main() {",
        ),
    ]);
    for (tag, main) in [("whole-class", class), ("whole-value", value)] {
        for standard in STANDARDS {
            let ran = run(tag, &program("", main.clone()), POLICY, standard);
            let want = End {
                stop: "refusal_free",
                stayers: vec!["app::tok::Kind"],
                plans: 1,
                judgments: 1,
            };
            assert_eq!(ran.end(), want, "{tag}");
            assert_eq!(ran.notes("Replace"), ["offered: use_unrecorded"], "{tag}");
        }
    }
}

const FIRST: &str = "KEY(a, 1)\nKEY(b, 1)\nKEY(, 1)\nKEY(b)\n";
const OPTIONAL: &str =
    "#define KEY(NAME, ...) __VA_OPT__(add(tok::kw_ ## NAME);) add(tok::kw_a);\n";

/// A body is written, and one expansion of it gives no name that verify can
/// take for the head: the pasted name is under `__VA_OPT__` and one key has no
/// more arguments, it goes through a macro that drops it, or a second head has an
/// argument that survives alone.
fn unanswered() -> [(&'static str, Files); 3] {
    let two = main_with(&[
        (KIND, "enum Kind { kw_a, kw_ = 0, kw = 1 };"),
        (BODY, "#define KEY(NAME, MORE) add(tok::kw_ ## NAME); add(tok::MORE ## NAME);\n"),
    ]);
    let dropped = main_with(&[
        (KIND, "enum Kind { kw_a = 0, kw_ = 1 };"),
        (
            BODY,
            "#define NO(x)
#define YES(x) x
#define KEY(NAME, F) add(tok::kw_ ## NAME); F(add(tok::kw_ ## NAME);)
",
        ),
    ]);
    [
        ("optional-name", program(FIRST, main_with(&[(KIND, WITH_EMPTY), (BODY, OPTIONAL)]))),
        ("second-head", program("KEY(a, kw_)\nKEY(, kw)\n", two)),
        ("dropped-name", program("KEY(a, YES)\nKEY(, NO)\n", dropped)),
    ]
}

/// The gate refused the image with the body written, for names that no reader
/// answers for. What moves in `main.cpp` stays for it, and the names of the other
/// files are published (`spec/landed/migrate/WP-897.md` §5).
fn costs_its_file(tag: &str, ran: &Ran) {
    let want = End { stop: "refusal_free", stayers: HELD.to_vec(), plans: 2, judgments: 2 };
    assert_eq!(ran.end(), want, "{tag}");
    let stays = [("app::Table", "gate_files"), ("app::other()", "gate_files")];
    assert_eq!(ran.stays(), stays, "{tag}");
    let patch = ran.patch();
    let files = ["free.h", "free.cpp"].iter().all(|file| patch.contains(file));
    assert!(files && !patch.contains("main.cpp"), "{tag}: {patch}");
}

/// Each of these runs published the other files before the empty operand was a
/// landing, for the body was refused then. They still do.
#[test]
fn wp897_no_run_ends_with_less_when_an_expansion_in_the_body_cannot_answer() {
    let _back_out = one_pass::back_out_by_compiler();
    for (tag, files) in &unanswered() {
        for standard in STANDARDS {
            costs_its_file(tag, &run(tag, files, POLICY, standard));
        }
    }
}

/// `main.cpp` reads `free.h` too, and uses its names in the second program. The
/// first step holds what moves in the reader's own file, not all that the reader
/// reads, so the names of `free.h` still move
/// (`spec/landed/migrate/WP-897.md` §5).
#[test]
fn wp897_a_header_shared_with_the_body_still_moves() {
    let _back_out = one_pass::back_out_by_compiler();
    let lib = "#include \"dep/lib.h\"\n";
    let shared = [
        (KIND, WITH_EMPTY),
        (BODY, OPTIONAL),
        (lib, "#include \"dep/lib.h\"\n#include \"free.h\"\n"),
    ];
    let used = [&shared[..], &[("+ app::other()", "+ app::other() + app::free_one(app::Free())")]]
        .concat();
    for (tag, edits, user) in [("shared", &shared[..], false), ("shared-used", &used, true)] {
        for standard in STANDARDS {
            let ran = run(tag, &program(FIRST, main_with(edits)), POLICY, standard);
            let want = End { stop: "refusal_free", stayers: HELD.to_vec(), plans: 2, judgments: 2 };
            assert_eq!(ran.end(), want, "{tag}");
            let stays = [("app::Table", "gate_files"), ("app::other()", "gate_files")];
            assert_eq!(ran.stays(), stays, "{tag}");
            let patch = ran.patch();
            assert!(["free.h", "free.cpp"].iter().all(|file| patch.contains(file)), "{tag}");
            assert_eq!(patch.contains("main.cpp"), user, "{tag}: {patch}");
        }
    }
}

/// [`OPTIONAL`] in `keys.h`, a header with a name of its own, `Key`. Its expansions
/// are in `main.cpp`, which reads `more` as well.
fn body_in_a_header(more: &str) -> Files {
    let include = format!("#include \"dep/lib.h\"\n#include \"keys.h\"\n{more}");
    let lib = "#include \"dep/lib.h\"\n";
    let mut files = program(FIRST, main_with(&[(KIND, WITH_EMPTY), (BODY, ""), (lib, &include)]));
    let key = "#pragma once\nnamespace app { struct Key { int v = 0; }; }\n";
    files.push(("keys.h", format!("{key}{OPTIONAL}")));
    files
}

/// The gate names `keys.h`, the file of the body, but the key without an answer is in
/// `main.cpp`. The first step holds what moves there, and `Key` still moves, with
/// `free.h` in `main.cpp` as well (`spec/landed/migrate/WP-897.md` §5).
#[test]
fn wp897_a_body_in_a_header_holds_the_file_of_its_keys() {
    let _back_out = one_pass::back_out_by_compiler();
    for (tag, more) in [("header", ""), ("header-shared", "#include \"free.h\"\n")] {
        for standard in STANDARDS {
            let ran = run(tag, &body_in_a_header(more), POLICY, standard);
            let want = End { stop: "refusal_free", stayers: HELD.to_vec(), plans: 2, judgments: 2 };
            assert_eq!(ran.end(), want, "{tag}");
            let stays = [("app::Table", "gate_files"), ("app::other()", "gate_files")];
            assert_eq!(ran.stays(), stays, "{tag}");
            let patch = ran.patch();
            let written = ["free.h", "free.cpp", "keys.h"].iter().all(|file| patch.contains(file));
            assert!(written && !patch.contains("main.cpp"), "{tag}: {patch}");
        }
    }
}

/// `files` with `Table`, `other` and the keys in `table.h`, which `main.cpp` includes
/// before `main`. The value is the same.
fn keys_in_a_header(files: Files, main: &str) -> Files {
    let mut files = files;
    let text = files.iter_mut().find(|(name, _)| *name == "main.cpp").unwrap();
    let (table, _) = text.1.split_once("int main()").unwrap();
    let table = table.replace("int app::Table::fill()", "inline int app::Table::fill()");
    text.1 = format!("#include \"table.h\"\n{main}");
    files.push(("table.h", format!("#pragma once\n{table}")));
    files
}

/// The body and its keys are in `table.h`. The first step holds `third`, in the own
/// file of a reader, and the gate refuses the next image for the same body. Then what
/// moves in `table.h` stays, and `free.h`, which `main.cpp` reads, still moves
/// (`spec/landed/migrate/WP-897.md` §5).
#[test]
fn wp897_a_body_and_its_keys_in_a_header_take_the_second_step() {
    let _back_out = one_pass::back_out_by_compiler();
    let main = "#include \"free.h\"
int two();
int main() { return app::Table().fill() + app::other() + two(); }
";
    let two = "#include \"table.h\"
namespace app { int third() { return 0; } }
int two() { return app::Table().fill() + app::third(); }
";
    let files = program(FIRST, main_with(&[(KIND, WITH_EMPTY), (BODY, OPTIONAL)]));
    let mut files = keys_in_a_header(files, main);
    files.push(("two.cpp", two.to_owned()));
    for standard in STANDARDS {
        let ran = run("second-step", &files, POLICY, standard);
        let stayers = vec!["app::Table", "app::other()", "app::third()", "app::tok::Kind"];
        let want = End { stop: "refusal_free", stayers, plans: 3, judgments: 3 };
        assert_eq!(ran.end(), want);
        assert!(ran.stays().iter().all(|(_, reason)| *reason == "gate_files"));
        let patch = ran.patch();
        assert!(["free.h", "free.cpp"].iter().all(|file| patch.contains(file)), "{patch}");
    }
}

/// The body is in `keys.h` with `Key`, the keys are in `table.h`, and `main.cpp` has a
/// name of its own. No step before the last holds `Table`, whose keys need the prefix:
/// four plans and four judgments, the worst case. With `free.h` in `main.cpp`
/// everything that moves is read there, and nothing is left to write. The refusal of
/// the body ended alike in both (`docs/wp/WP-897.md`).
#[test]
fn wp897_a_body_and_its_keys_in_two_headers_take_the_third_step() {
    let _back_out = one_pass::back_out_by_compiler();
    let last = "namespace app { int last() { return 0; } }
int main() { return app::Table().fill() + app::other() + app::last(); }
";
    let held = ["app::Key", "app::Table", "app::last()", "app::other()", "app::tok::Kind"];
    let all = [&held[..], &["app::Free", "app::free_one(app::Free)"]].concat();
    for (tag, more, stop, stayers) in [
        ("third-step", "", "refusal_free", held.to_vec()),
        ("third-step-shared", "#include \"free.h\"\n", "base_verified", all),
    ] {
        let files = keys_in_a_header(body_in_a_header(""), &format!("{more}{last}"));
        let mut stayers = stayers;
        stayers.sort_unstable();
        for standard in STANDARDS {
            let ran = run(tag, &files, POLICY, standard);
            let want = End { stop, stayers: stayers.clone(), plans: 4, judgments: 4 };
            assert_eq!(ran.end(), want, "{tag}");
            assert!(ran.stays().iter().all(|(_, reason)| *reason == "gate_files"), "{tag}");
            let patch = ran.patch();
            assert_eq!(patch.contains("free.h"), stop == "refusal_free", "{tag}: {patch}");
            assert_eq!(patch.is_empty(), stop == "base_verified", "{tag}: {patch}");
        }
    }
}

/// No empty operand here: one expansion drops the pasted name, by a macro that
/// ignores its argument or by `__VA_OPT__`. The whole run published nothing.
#[test]
fn wp897_a_dropped_pasted_name_does_not_fail_the_run() {
    let _back_out = one_pass::back_out_by_compiler();
    let kind = (KIND, "enum Kind { kw_a, kw_b, kw_ = 4, kw };");
    let select = "#define SEL0(x)
#define SEL1(x) x
#define KEY(NAME, ON) SEL##ON(add(tok::kw_ ## NAME);) add(tok::kw_a);
";
    let selected = main_with(&[kind, (BODY, select), ("  return n - 1;\n", "  return n;\n")]);
    for (tag, files) in [
        ("dropped-select", program("KEY(a, 1)\nKEY(b, 0)\n", selected)),
        (
            "dropped-optional",
            program("KEY(a, 1)\nKEY(b, 1)\nKEY(b)\n", main_with(&[kind, (BODY, OPTIONAL)])),
        ),
    ] {
        for standard in STANDARDS {
            costs_its_file(tag, &run(tag, &files, POLICY, standard));
        }
    }
}

/// Known loss (`docs/wp/WP-897.md`): `--site-ladders` has no step that keeps
/// back what an image was refused for. Before the empty operand was a landing the
/// body was refused in the plan, and that mode published the other files.
#[test]
fn wp897_known_loss_site_ladders_publish_nothing_when_an_expansion_cannot_answer() {
    let [(tag, files), ..] = unanswered();
    for standard in STANDARDS {
        let ran = run_in(&["--site-ladders"], tag, &files, POLICY, standard);
        assert_eq!(ran.end().stop, "unattributed_spelling");
        assert_eq!(ran.patch(), "");
    }
}

/// An argument that survives an empty paste ends the anchor at its own operand,
/// those of the other expansions end at the last one (`docs/wp/WP-897.md`, Out of
/// scope). Neither head obligation is complete, so the gate refuses the image
/// with the body written, and that costs what the readers of its file read.
#[test]
fn wp897_an_argument_that_survives_alone_costs_its_file() {
    let _back_out = one_pass::back_out_by_compiler();
    let main = main_with(&[
        (KIND, "enum Kind { kw, kwa = 0, kwb };"),
        (BODY, "#define KEY(NAME, MORE) add(tok::NAME ## MORE);\n"),
    ]);
    let files = program("KEY(kw, a)\nKEY(kw, b)\nKEY(kw,)\n", main);
    for standard in STANDARDS {
        costs_its_file("argument", &run("argument", &files, POLICY, standard));
    }
}
