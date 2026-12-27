//! The refusal-chain census (`spec/harness.md` §6.6, `requal-chains.<round>`):
//! with `SLIP_REQUAL_CENSUS=1` a refused site keeps evaluating each later
//! requalification step as if the earlier refusal had admitted, and the run writes
//! the ordered chain per site. The census only observes: verdicts, edits and pins
//! are the same with it on or off.
use super::*;
use std::collections::{BTreeMap, BTreeSet};

/// One `slip migrate run` (`legacy` to `acme`, `dep/` read-only) with the census
/// on or off; both runs of a case read the same sources.
struct CensusRun {
    out: PathBuf,
    summary: Value,
}

/// A case's two runs, census on and off, with the root that holds them.
struct Inert {
    _root: case_scratch::Scratch,
    on: CensusRun,
}

impl CensusRun {
    fn store(&self, name: &str) -> Option<String> {
        fs::read_to_string(self.out.join("store").join(name)).ok()
    }

    fn rounds(&self) -> usize {
        rounds_of(&self.summary).len()
    }

    /// Round `r`'s `requal-chains.<r>` lines, split into columns.
    fn chains(&self, r: usize) -> Vec<Vec<String>> {
        let text = self.store(&format!("requal-chains.{r}")).unwrap_or_default();
        text.lines().map(|l| l.split('\t').map(str::to_owned).collect()).collect()
    }
}

/// A case's sources under a fresh root: `src/` with `files` and the compile
/// database of `tus`.
fn census_case(tag: &str, files: &[(&str, &str)], tus: &[&str]) -> case_scratch::Scratch {
    let root = test_root(&format!("requal-chains-{tag}"));
    let src = root.join("src");
    fs::create_dir_all(src.join("dep")).unwrap();
    for (path, text) in files {
        fs::write(src.join(path), text).unwrap();
    }
    write_cdb(&src, oracle::oracle().as_command_word(), tus);
    root
}

fn census_run(root: &Path, census: bool) -> CensusRun {
    let src = root.join("src");
    let out = root.join(if census { "on" } else { "off" });
    fs::create_dir(&out).unwrap();
    let mut cmd = proc::program(slip_bin());
    cmd.args(["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    for (flag, path) in [
        ("--db", &src.join("compile_commands.json")),
        ("--owned", &src),
        ("--readonly", &src.join("dep")),
        ("--policy", &root.join("policy")),
        ("--store", &out.join("store")),
        ("--summary", &out.join("summary.json")),
        ("--patch", &out.join("final.patch")),
        ("--vfs", &out.join("vfs.json")),
        ("--declared", &out.join("declared.decl")),
        ("--relative-to", &src),
    ] {
        cmd.arg(flag).arg(path);
    }
    cmd.env("SLIP_HARNESS", "1");
    if census {
        cmd.env("SLIP_REQUAL_CENSUS", "1");
    } else {
        cmd.env_remove("SLIP_REQUAL_CENSUS");
    }
    let done = cmd.output().unwrap();
    assert!(
        done.status.success(),
        "{}: {}\n{}",
        out.display(),
        String::from_utf8_lossy(&done.stdout),
        String::from_utf8_lossy(&done.stderr)
    );
    let summary = json::parse(&fs::read(out.join("summary.json")).unwrap()).unwrap();
    CensusRun { out, summary }
}

/// `v` without what a run measures (wall time, memory) or where it wrote.
fn decided(v: &Value, on: &Path, off: &Path) -> Value {
    match v {
        Value::Object(fields) => Value::Object(
            fields
                .iter()
                .filter(|(k, _)| {
                    !(k.contains("wall")
                        || k.contains("rss")
                        || k.ends_with("_ns")
                        || k == "phases")
                })
                .map(|(k, v)| (k.clone(), decided(v, on, off)))
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.iter().map(|v| decided(v, on, off)).collect()),
        Value::Str(s) => Value::Str(
            s.replace(&*on.to_string_lossy(), "<out>").replace(&*off.to_string_lossy(), "<out>"),
        ),
        v => v.clone(),
    }
}

/// The census on and off decide the same: the summary (less what the run
/// measures), each round's basis, pin and stay explanations, and the patch are
/// byte-identical; only the census run writes `requal-chains.<round>`.
fn assert_census_inert(tag: &str, files: &[(&str, &str)], tus: &[&str], policy: &str) -> Inert {
    let root = census_case(tag, files, tus);
    fs::write(root.join("policy"), policy).unwrap();
    let off = census_run(&root, false);
    let on = census_run(&root, true);
    assert_eq!(
        decided(&on.summary, &on.out, &off.out),
        decided(&off.summary, &on.out, &off.out),
        "{tag}: summaries differ"
    );
    assert_eq!(on.rounds(), off.rounds(), "{tag}");
    for r in 1..=on.rounds() {
        for name in ["pins-explain", "stay-explain"] {
            let name = format!("{name}.{r}");
            assert_eq!(on.store(&name), off.store(&name), "{tag}: {name}");
        }
        let basis = format!("basis.{r}");
        assert_eq!(
            fs::read(on.out.join("store").join(&basis)).ok(),
            fs::read(off.out.join("store").join(&basis)).ok(),
            "{tag}: {basis}"
        );
        assert!(off.store(&format!("requal-chains.{r}")).is_none(), "{tag}: round {r}");
        assert!(on.store(&format!("requal-chains.{r}")).is_some(), "{tag}: round {r}");
    }
    assert_eq!(
        fs::read_to_string(on.out.join("final.patch")).ok(),
        fs::read_to_string(off.out.join("final.patch")).ok(),
        "{tag}: patch"
    );
    Inert { _root: root, on }
}

/// The columns of the chain at `file` `lo` in `chains`.
fn chain_at<'a>(chains: &'a [Vec<String>], file: &str, lo: u64) -> &'a [String] {
    let found: Vec<&Vec<String>> = chains
        .iter()
        .filter(|c| c[1].ends_with(&format!("/{file}")) && c[2] == lo.to_string())
        .collect();
    assert_eq!(found.len(), 1, "{file}@{lo}: {chains:#?}");
    found[0]
}

/// A chain's links as `step=outcome`, in order.
fn links(chain: &[String]) -> Vec<String> {
    chain[9..]
        .iter()
        .map(|col| {
            let f: BTreeMap<&str, &str> =
                col.split(';').filter_map(|x| x.split_once('=')).collect();
            assert!(f.contains_key("record"), "{col}");
            format!("{}={}", f["step"], f["outcome"])
        })
        .collect()
}

/// Round `r`'s `site` lines of `pins-explain.<r>`: (file, lo, hi) to the
/// number of keys the site pins.
fn site_pins(run: &CensusRun, r: usize) -> BTreeMap<(String, String, String), String> {
    let text = run.store(&format!("pins-explain.{r}")).unwrap();
    text.lines()
        .filter(|l| l.starts_with("site\t"))
        .map(|l| {
            let c: Vec<&str> = l.split('\t').collect();
            ((c[3].to_owned(), c[4].to_owned(), c[5].to_owned()), c[7].to_owned())
        })
        .collect()
}

/// The offset of `needle` in `text`.
fn offset(text: &str, needle: &str) -> u64 {
    text.find(needle).unwrap_or_else(|| panic!("{needle}")) as u64
}

const BASE_RO: &str = "#pragma once\nnamespace legacy {\nint dep_anchor();\n}\n";

/// Macro-opened reopenings of `legacy` refuse their openings, which defers the
/// out-of-line declarators of `IO` (`declarator_placement_unknown`); one of
/// them is written in a macro argument, which its landing refuses first.
const YAML_H: &str = "#pragma once
#include \"dep/base.h\"
namespace legacy {
namespace yaml {
struct Node { int v; };
struct IO {
  int v;
  IO(int x);
  ~IO();
  void set(int x);
  Node *get();
  Node val();
  static int count;
};
template <class T> struct Seq {};
}
}
#define REOPEN_SEQ(T) \\
  namespace legacy { namespace yaml { \\
    template <> struct Seq<T> { static int tag() { return 1; } }; \\
  } }
REOPEN_SEQ(int)
REOPEN_SEQ(long)
#define Q(x) x
";
const YAML_CPP: &str = "#include \"yaml_traits.h\"
using namespace legacy;
yaml::IO::IO(int x) : v(x) { ++count; }
yaml::IO::~IO() { --count; }
void Q(yaml::IO::set)(int x) { v = x; }
yaml::Node *yaml::IO::get() { return nullptr; }
yaml::Node yaml::IO::val() { return yaml::Node{v}; }
int yaml::IO::count = 0;
int main() { return 0; }
";

fn yaml_files() -> [(&'static str, &'static str); 3] {
    [("dep/base.h", BASE_RO), ("yaml_traits.h", YAML_H), ("yaml_traits.cpp", YAML_CPP)]
}

/// The census only observes. A staying declared-only function whose parameter
/// type would move is refused by the S2 linkage guard (`linkage_identity`), and
/// the census records it; with the census on, every round decides the same
/// (summary less what the run measures, basis, pin and stay explanations,
/// patch) as with it off. Each test below checks the same of its own case.
#[test]
fn requal_census_on_and_off_decide_the_same() {
    let h = "namespace legacy {
enum class Mode : unsigned { A = 1, B = 2 };
using ModeAlias = Mode;
int handle(ModeAlias m);
inline int moves() { return 7; }
}
";
    let m = "#include \"h.h\"
int main() { return legacy::handle(legacy::Mode::A) - legacy::moves(); }
";
    let case = assert_census_inert("linkage", &[("h.h", h), ("m.cpp", m)], &["m.cpp"], "");
    let round1 = case.on.chains(1);
    assert_eq!(round1.len(), 1, "{round1:?}");
    let chain = chain_at(&round1, "h.h", offset(h, "handle"));
    assert_eq!(chain[4], "legacy::handle(legacy::Mode)", "{chain:?}");
    assert_eq!(links(chain), ["linkage=refused:linkage_identity:key_changed"]);
}

/// A declarator written in a macro argument is refused at its landing
/// (`crossing:declarative`); past it, P0 admits and Kiln's declarator placement
/// refuses too: the chain lists both refusals, in the planner's order. A root
/// opening written in a macro body lists each of its block refusals, then where
/// its name is. Each chain is a site of the pin explanation, with its pins.
#[test]
fn requal_chain_lists_stacked_refusals_in_order() {
    let case = assert_census_inert("stacked", &yaml_files(), &["yaml_traits.cpp"], "");
    let run = &case.on;
    let round1 = run.chains(1);
    let at = offset(YAML_CPP, "yaml::IO::set");
    let chain = chain_at(&round1, "yaml_traits.cpp", at);
    assert_eq!(chain[0], "chain");
    assert_eq!(chain[4], "legacy::yaml::IO", "{chain:?}");
    assert_eq!(chain[7], "blocking=true", "{chain:?}");
    assert_eq!(
        chain[8],
        "signature=landing=refused:crossing:declarative \
         > declarator=refused:declarator_placement_unknown",
        "{chain:?}"
    );
    assert_eq!(
        links(chain),
        [
            "landing=refused:crossing:declarative",
            "p0=admitted",
            "declarator=refused:declarator_placement_unknown",
        ]
    );
    // The same declarator unwritten in a macro refuses only at its placement.
    let plain = chain_at(&round1, "yaml_traits.cpp", offset(YAML_CPP, "yaml::IO::get"));
    assert_eq!(links(plain), ["p0=admitted", "declarator=refused:declarator_placement_unknown"]);
    // The macro-opened root: two block refusals, then its name in the macro body.
    let open = offset(YAML_H, "REOPEN_SEQ(int)\n");
    let root = chain_at(&round1, "yaml_traits.h", open);
    assert_eq!(root[4], "legacy", "{root:?}");
    assert_eq!(
        links(root),
        ["block=refused:include_split", "block=refused:macro_body", "located=refused:macro_body"]
    );
    // Each chain is a blocking site of the pin explanation, with its pins.
    let sites = site_pins(run, 1);
    for c in &round1 {
        let keys = c[6].strip_prefix("pins=").unwrap().split(',').filter(|k| !k.is_empty());
        let site = (c[1].clone(), c[2].clone(), c[3].clone());
        assert_eq!(sites.get(&site), Some(&format!("pins={}", keys.count())), "{c:?}");
    }
    // Round 2, with the declarators' openings pinned: the landing alone refuses,
    // and the split session the spelling asks for admits.
    let round2 = run.chains(2);
    assert_eq!(
        links(chain_at(&round2, "yaml_traits.cpp", at)),
        [
            "landing=refused:crossing:declarative",
            "p0=admitted",
            "split_session=admitted",
            "spell=admitted"
        ]
    );
}

/// A step that needs an earlier step's output records `blocked_by`, never an
/// answer: a wrap refused (P-name over a macro named `namespace`) leaves the
/// root's first cut unproved, and a root the fold refuses (its stayer in an
/// included file: no run covers it) has no wrap plan to ask.
#[test]
fn requal_chain_blocked_by_names_the_refused_step() {
    let basic = "namespace legacy {\nint m1() { return 1; }\nint s() { return 2; }\nint m2() { return 3; }\n}\n";
    let named = format!("{basic}#define namespace namespace\n");
    let case =
        assert_census_inert("wrap", &[("a.cpp", named.as_str())], &["a.cpp"], "stay legacy::s()\n");
    let round1 = case.on.chains(1);
    let chain = chain_at(&round1, "a.cpp", 0);
    assert_eq!(chain[4], "legacy", "{chain:?}");
    assert_eq!(
        links(chain),
        ["wrap=refused:stay_not_honoured:macro_name:namespace", "root_cut=blocked_by:wrap"]
    );
    assert_eq!(
        chain[8],
        "signature=wrap=refused:stay_not_honoured:macro_name:namespace > root_cut=blocked_by:wrap"
    );
    let files = [
        ("inner.h", "namespace a {\nint m() { return 1; }\nint s() { return 2; }\n}\n"),
        ("a.cpp", "namespace legacy {\n#include \"inner.h\"\n}\n"),
    ];
    let case = assert_census_inert("block", &files, &["a.cpp"], "stay legacy::a::s()\n");
    let round1 = case.on.chains(1);
    assert_eq!(
        links(chain_at(&round1, "a.cpp", 0)),
        ["block=refused:stay_not_honoured", "located=admitted", "wrap=blocked_by:block"]
    );
}

/// A plain root the fold refuses at its block (an opaque `#embed` reading of
/// the header: `include_split`; its stayer then uncovered: `stay_not_honoured`)
/// with no member refusal: the basis holds no root movers row for it, so the
/// wrap cannot be planned, and the chain records `wrap=blocked_by:block`
/// rather than a guess.
#[test]
fn requal_chain_fold_refused_root_without_member_refusal_is_blocked_by_block() {
    let h =
        "#pragma once\nnamespace legacy {\nint moves() { return 1; }\nint s() { return 2; }\n}\n";
    let files = [
        ("a.h", h),
        ("a.cpp", "#include \"a.h\"\nint main() { return legacy::moves() + legacy::s(); }\n"),
        (
            "e.cpp",
            "const unsigned char data[] = {\n#embed \"a.h\"\n};\nint main() { return data[0]; }\n",
        ),
    ];
    let case = assert_census_inert("embed", &files, &["a.cpp", "e.cpp"], "stay legacy::s()\n");
    let round1 = case.on.chains(1);
    assert_eq!(
        links(chain_at(&round1, "a.h", offset(h, "namespace legacy"))),
        [
            "block=refused:include_split",
            "block=refused:stay_not_honoured",
            "located=admitted",
            "wrap=blocked_by:block"
        ]
    );
}

/// An observer that records one chain twice (two references in one expansion
/// of a read-only macro, one site) counts once: `obs` is the number of
/// observers, not of the rows they walked.
#[test]
fn requal_chain_counts_an_observer_once() {
    let src = "#include \"a.h\"\n#include \"dep/ro.h\"\nint legacy::moves() { return 1; }\nint a() { return TWO(); }\nint main() { return a(); }\n";
    let files = [
        ("a.h", "#pragma once\nnamespace legacy { int moves(); }\n"),
        ("dep/ro.h", "#define TWO() legacy::moves() + legacy::moves()\n"),
        ("a.cpp", src),
    ];
    let case = assert_census_inert("observer-once", &files, &["a.cpp"], "");
    let round1 = case.on.chains(1);
    let chain = chain_at(&round1, "a.cpp", offset(src, "TWO();"));
    assert_eq!(links(chain), ["p0=admitted", "located=refused:macro_body"]);
    assert_eq!(chain[5], "obs=1", "{chain:?}");
}

/// A directive's U1 refusal (`spec/harness.md` §6.6 `old_leg_unrenamed`) pins
/// two movers through one site: the chain carries both keys, and they are the
/// stay explanation's S6 pins, which `scripts/requal_chains.py` joins on.
#[test]
fn requal_chain_pins_join_the_stay_explanation() {
    let files = [
        ("dep/late.h", "namespace legacy { inline int stays() { return 2; } }\n"),
        (
            "a.cpp",
            "namespace legacy { int moves() { return 1; } int other() { return 3; } }\n\
             using namespace legacy;\n#include \"dep/late.h\"\n\
             int user() { return moves() + other() + stays(); }\n",
        ),
    ];
    let case = assert_census_inert("dvu", &files, &["a.cpp"], "");
    let run = &case.on;
    let round1 = run.chains(1);
    assert_eq!(round1.len(), 1, "{round1:?}");
    let chain = &round1[0];
    assert_eq!(links(chain), ["dvu=refused:directive_visibility_unknown:old_leg_unrenamed"]);
    let keys: BTreeSet<&str> = chain[6].strip_prefix("pins=").unwrap().split(',').collect();
    let stay = run.store(&format!("stay-explain.{}", run.rounds())).unwrap();
    let s6: BTreeSet<&str> = stay
        .lines()
        .filter(|l| l.starts_with("S6\tpin\t"))
        .map(|l| l.split('\t').nth(3).unwrap())
        .collect();
    assert_eq!(keys.len(), 2, "{chain:?}");
    assert_eq!(keys, s6, "{stay}");
}

/// A root opened by a macro whose wrap Kiln certifies, but whose first cut
/// Kiln's split session refuses (WP-426's shape): the wrap admits and the root
/// cut carries Kiln's refusal, with the record it read.
///
/// The destination is an inline namespace, so the whole block is refused before that
/// (`inline_mismatch`). With `namespace acme {}` Kiln WP-6068
/// certifies the cut
/// (`wp802_a_root_of_a_macro_moves_into_a_populated_destination`).
#[test]
fn requal_chain_root_cut_carries_kilns_refusal() {
    let src = "inline namespace acme {}\n#define OPEN namespace legacy {\nOPEN\nint moves() { return 1; }\n}\n";
    let case = assert_census_inert("root-cut", &[("a.cpp", src)], &["a.cpp"], "");
    let round1 = case.on.chains(1);
    assert_eq!(round1.len(), 1, "{round1:?}");
    let chain = chain_at(&round1, "a.cpp", offset(src, "OPEN\nint"));
    assert_eq!(
        links(chain),
        [
            "block=refused:inline_mismatch",
            "wrap=admitted",
            "root_cut=refused:split_projection:QualifierUnstable"
        ]
    );
    assert!(chain[11].contains(";record=kiln.requal.split;"), "{chain:?}");
}

/// WP-264 with the census (`spec/harness.md` §6.6): the pasted call of
/// `wp264_resident_pasted_call_pins_its_bringer`. Once the gate makes `g` a
/// bringer holder, the WP-398 walk's spelling of the pasted name is refused at
/// its landing (`crossing`), and that refusal pins the bringer `R`. The census
/// decides the same with it on and off, and records that refusal's chain.
#[test]
fn requal_census_records_a_bringer_holders_crossing_refusal() {
    let m = "namespace legacy { template <class T> int do_f(T &, int) { return 1; } }
namespace legacy { struct R {}; }
namespace acme { int do_f(legacy::R &, int) { return 5; } }
using namespace legacy;
#define CALL(p) p##_f(r, 0)
int g() { R r; return CALL(do); }
int main() { return g() - 1; }
";
    let case = assert_census_inert(
        "wp264-crossing",
        &[("dep/base.h", BASE_RO), ("m.cpp", m)],
        &["m.cpp"],
        "stay legacy::do_f\n",
    );
    // Round 1 refuses nothing: the gate makes `g` a bringer holder after it.
    for r in (1..=case.on.rounds()).filter(|&r| r != 2) {
        assert!(case.on.chains(r).is_empty(), "round {r}: {:?}", case.on.chains(r));
    }
    let round2 = case.on.chains(2);
    assert_eq!(round2.len(), 1, "{round2:?}");
    let chain = chain_at(&round2, "m.cpp", offset(m, "CALL(do)"));
    assert_eq!(chain[4], "legacy::do_f<legacy::R>(legacy::R &, int)", "{chain:?}");
    assert_eq!(chain[7], "blocking=true", "{chain:?}");
    assert_eq!(links(chain), ["p0=admitted", "located=refused:crossing"]);
}
