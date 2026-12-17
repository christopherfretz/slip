//! WP-172 Stage 2 end-to-end tests (`docs/wp/WP-172.md` item 10) and
//! adversarial variant sweeps:
//! `slip parse --owned` -> `slip declare` (`enumerate`, `members`, `unlisted`,
//! `--existing-list`, `--members-only`, `-j`) -> `slip verify` (including
//! staleness checks and fail-closed corruption/missing-data guards).

mod common;
#[path = "../../../tests/common/oracle.rs"]
mod oracle;
#[path = "../../../tests/common/proc.rs"]
mod proc;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Output;

use slip_exec::store::{Access, Store};
use slip_model::declared::Declared;
use slip_model::digests::SCHEME;
use slip_model::hash::content_digest;
use slip_model::keys::{Key, KeyKind, Name, Parent, Rule};
use slip_model::owned_lists::{ExistingRecord, OwnedList, Space};
use slip_model::transform::Ownership;
use slip_model::{Digest, Phase, Plan, Shard};
use slip_reduce::existing::{Amend, Selected, Spaces};

const SLIP: &str = env!("CARGO_BIN_EXE_slip");

struct Fixture {
    root: case_scratch::Scratch,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let root = case_scratch::Scratch::from_root(
            common::work_root,
            &format!("slip-cli-wp172-s2-{name}"),
        )
        .unwrap()
        .canonicalized()
        .unwrap();
        Self { root }
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    fn write(&self, rel: &str, text: &str) -> PathBuf {
        let p = self.path(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, text).unwrap();
        p
    }

    fn db(&self, rel: &str, entries: &[(&str, &str)]) -> PathBuf {
        let dir = json_string(self.root.to_str().unwrap());
        let items: Vec<String> = entries
            .iter()
            .map(|(file, command)| {
                format!(
                    "{{\"directory\": {dir}, \"file\": {}, \"command\": {}}}",
                    json_string(file),
                    json_string(command)
                )
            })
            .collect();
        self.write(rel, &format!("[\n{}\n]\n", items.join(",\n")))
    }

    fn slip(&self, args: &[&str]) -> Output {
        proc::program(SLIP).args(args).current_dir(&self.root).output().unwrap()
    }
}

fn json_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn parse_hex_line(stdout: &[u8], prefix: &str) -> Digest {
    let text = String::from_utf8_lossy(stdout);
    let line = text
        .lines()
        .find(|l| l.starts_with(prefix))
        .unwrap_or_else(|| panic!("missing `{prefix}` in:\n{text}"));
    let hex = line.strip_prefix(prefix).unwrap().split_whitespace().next().unwrap();
    assert_eq!(hex.len(), 64, "bad digest `{hex}`");
    let mut b = [0u8; 32];
    for (i, slot) in b.iter_mut().enumerate() {
        *slot = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap();
    }
    Digest(b)
}

fn assert_code(out: &Output, code: i32, ctx: &str) {
    assert_eq!(
        out.status.code(),
        Some(code),
        "{ctx}: expected exit {code}, got {:?}\nstdout:\n{}\nstderr:\n{}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

fn read_plan(store: &Store, id: &Digest) -> Plan {
    Plan::from_bytes(&store.read_plan(id).unwrap().unwrap()).unwrap()
}

fn s(p: &Path) -> &str {
    p.to_str().unwrap()
}

/// WP-172 item 10.1a: WP-144's cross-observer collision with `enumerate`.
/// `a.cpp`'s `acme::x()` is listed from `a.cpp`'s map shard; `b.cpp` moves
/// `legacy::x()` onto `acme::x()` and is caught as a mismatch (`NotVerified`).
#[test]
fn wp172_item10_wp144_collision_across_observers_is_not_verified() {
    let fx = Fixture::new("collide");
    fx.write(
        "pre/a.cpp",
        "namespace acme { int x() { return 1; } }\nnamespace legacy { int g() { return 2; } }\n",
    );
    fx.write("pre/b.cpp", "namespace legacy { int x() { return 3; } int h() { return 4; } }\n");
    fx.write("post/a.cpp", "namespace acme { int x() { return 1; } int g() { return 2; } }\n");
    fx.write("post/b.cpp", "namespace acme { int x() { return 3; } int h() { return 4; } }\n");

    let db = fx.db(
        "cdb.json",
        &[
            ("pre/a.cpp", "clang++ -std=c++20 -c pre/a.cpp"),
            ("pre/b.cpp", "clang++ -std=c++20 -c pre/b.cpp"),
        ],
    );
    let store = fx.path("store");
    let pre = fx.path("pre");
    let post = fx.path("post");

    let parsed =
        fx.slip(&["parse", "--db", s(&db), "--store", s(&store), "--owned", s(&pre), "-j2"]);
    assert_code(&parsed, 0, "parse");
    let plan_id = parse_hex_line(&parsed.stdout, "plan ");

    let text = fx.write("decl.txt", "relocate legacy => :: acme\nenumerate\n");
    let decl = fx.path("out.decl");
    let review = fx.path("review.txt");
    // Deliberately select ONLY `b.cpp` via `--only b.cpp` to also prove
    // `enumerate` reads EVERY observer of the plan (`a.cpp` included), NOT just
    // the selection! (Kills mutation "the plan's selection used for the lists".)
    let declared = fx.slip(&[
        "declare",
        "--plan",
        &plan_id.to_string(),
        "--from",
        s(&text),
        "--out",
        s(&decl),
        "--existing-list",
        s(&review),
        "--owned",
        s(&pre),
        "--root",
        s(&pre),
        "--post",
        s(&post),
        "--store",
        s(&store),
        "--only",
        "b.cpp",
    ]);
    assert_code(&declared, 0, "declare");
    let d_out = String::from_utf8_lossy(&declared.stdout);
    assert!(d_out.contains("existing 1\n"), "{d_out}");
    assert!(d_out.contains("existing_local 0\n"), "{d_out}");
    assert!(
        d_out.contains("enumerated 0 1 0 from 2 lists of 2 observers, 0 without an ok map shard"),
        "{d_out}"
    );
    let review_text = std::fs::read_to_string(&review).unwrap();
    assert!(review_text.contains("entity ") && review_text.contains("acme::x()"), "{review_text}");

    let verified = fx.slip(&[
        "verify",
        "--plan",
        &plan_id.to_string(),
        "--declared",
        s(&decl),
        "--root",
        s(&pre),
        "--post",
        s(&post),
        "--store",
        s(&store),
        "-j2",
    ]);
    assert_code(&verified, 1, "verify must report NotVerified");
    let v_out = String::from_utf8_lossy(&verified.stdout);
    assert!(v_out.contains("mismatch 1"), "{v_out}");
    assert!(v_out.contains("verified 1"), "{v_out}");
    assert!(v_out.contains("verdict not verified"), "{v_out}");
}

/// WP-172 item 10.1b: `static` twin of the cross-observer collision.
/// `a.cpp` has `namespace acme { static int x() ... }` and `b.cpp` has
/// `namespace legacy { static int x() ... }`. `enumerate` produces ONE
/// `existing_local` entry `(acme::x(), pre/a.cpp)` (none for `b.cpp`, because
/// `b.cpp`'s pre-image only had `legacy::x()`), so `a.cpp`'s `static x()` stays
/// existing while `b.cpp`'s moved `static x()` is mapped to `legacy::x()`, and
/// both observers verify (`Verified`).
#[test]
fn wp172_item10_wp144_static_twin_is_verified() {
    let fx = Fixture::new("static-twin");
    fx.write(
        "pre/a.cpp",
        "namespace acme { static int x() { return 1; } }\n\
         namespace legacy { int g() { return 2; } }\n\
         int ua() { return acme::x() + legacy::g(); }\n",
    );
    fx.write(
        "pre/b.cpp",
        "namespace legacy { static int x() { return 3; } int h() { return 4; } }\n\
         int ub() { return legacy::x() + legacy::h(); }\n",
    );
    fx.write(
        "post/a.cpp",
        "namespace acme { static int x() { return 1; } int g() { return 2; } }\n\
         int ua() { return acme::x() + acme::g(); }\n",
    );
    fx.write(
        "post/b.cpp",
        "namespace acme { static int x() { return 3; } int h() { return 4; } }\n\
         int ub() { return acme::x() + acme::h(); }\n",
    );

    let db = fx.db(
        "cdb.json",
        &[
            ("pre/a.cpp", "clang++ -std=c++20 -c pre/a.cpp"),
            ("pre/b.cpp", "clang++ -std=c++20 -c pre/b.cpp"),
        ],
    );
    let store = fx.path("store");
    let pre = fx.path("pre");
    let post = fx.path("post");

    let parsed = fx.slip(&["parse", "--db", s(&db), "--store", s(&store), "--owned", s(&pre)]);
    assert_code(&parsed, 0, "parse");
    let plan_id = parse_hex_line(&parsed.stdout, "plan ");

    let text = fx.write("decl.txt", "relocate legacy => :: acme\nenumerate\n");
    let decl = fx.path("out.decl");
    let review = fx.path("review.txt");
    let declared = fx.slip(&[
        "declare",
        "--plan",
        &plan_id.to_string(),
        "--from",
        s(&text),
        "--out",
        s(&decl),
        "--existing-list",
        s(&review),
        "--owned",
        s(&pre),
        "--root",
        s(&pre),
        "--post",
        s(&post),
        "--store",
        s(&store),
    ]);
    assert_code(&declared, 0, "declare");
    let d_out = String::from_utf8_lossy(&declared.stdout);
    assert!(d_out.contains("existing 0\n"), "{d_out}");
    assert!(d_out.contains("existing_local 1\n"), "{d_out}");
    assert!(d_out.contains("enumerated 0 0 1 from 2 lists of 2 observers"), "{d_out}");

    let decoded = Declared::from_bytes(&std::fs::read(&decl).unwrap()).unwrap();
    assert!(decoded.existing().is_empty());
    assert_eq!(decoded.existing_local().len(), 1);
    assert!(decoded.existing_local()[0].file.ends_with(b"/pre/a.cpp"));

    let verified = fx.slip(&[
        "verify",
        "--plan",
        &plan_id.to_string(),
        "--declared",
        s(&decl),
        "--root",
        s(&pre),
        "--post",
        s(&post),
        "--store",
        s(&store),
    ]);
    assert_code(&verified, 0, "verify");
}

/// WP-172 item 10.1c: shared `acme::detail` beside born-new `acme::newlib`.
/// `acme::newlib` becomes ONE whole entry (covering `acme::newlib::sub` too),
/// while `acme::detail` gets per-member entries because `legacy::detail` exists
/// in owned code (W3). Also exercises `members acme::newlib` amendment (item 10.6).
#[allow(clippy::too_many_lines, reason = "end-to-end parse, declare, and verify test")]
#[test]
fn wp172_item10_shared_detail_beside_newlib_and_members_amendment() {
    let fx = Fixture::new("shared-newlib");
    fx.write(
        "pre/a.cpp",
        "namespace acme {\n\
         namespace detail { int dx() { return 1; } static int ds() { return 2; } }\n\
         namespace newlib { int nx() { return 3; } namespace sub { int sw() { return 4; } } }\n\
         }\n\
         namespace legacy { namespace detail { int dy() { return 5; } } }\n\
         int u() { return acme::detail::dx() + acme::detail::ds() + acme::newlib::nx() + acme::newlib::sub::sw() + legacy::detail::dy(); }\n",
    );
    fx.write(
        "post/a.cpp",
        "namespace acme {\n\
         namespace detail { int dx() { return 1; } static int ds() { return 2; } int dy() { return 5; } }\n\
         namespace newlib { int nx() { return 3; } namespace sub { int sw() { return 4; } } }\n\
         }\n\
         int u() { return acme::detail::dx() + acme::detail::ds() + acme::newlib::nx() + acme::newlib::sub::sw() + acme::detail::dy(); }\n",
    );

    let db = fx.db("cdb.json", &[("pre/a.cpp", "clang++ -std=c++20 -c pre/a.cpp")]);
    let store = fx.path("store");
    let pre = fx.path("pre");
    let post = fx.path("post");

    let parsed = fx.slip(&["parse", "--db", s(&db), "--store", s(&store), "--owned", s(&pre)]);
    assert_code(&parsed, 0, "parse");
    let plan_id = parse_hex_line(&parsed.stdout, "plan ");

    // Default: 1 whole (`acme::newlib`), 1 wide (`acme::detail::dx()`), 1 local (`acme::detail::ds()`).
    let text = fx.write("decl.txt", "relocate legacy => :: acme\nenumerate\n");
    let decl = fx.path("out.decl");
    let review = fx.path("review.txt");
    let declared = fx.slip(&[
        "declare",
        "--plan",
        &plan_id.to_string(),
        "--from",
        s(&text),
        "--out",
        s(&decl),
        "--existing-list",
        s(&review),
        "--owned",
        s(&pre),
        "--root",
        s(&pre),
        "--post",
        s(&post),
        "--store",
        s(&store),
    ]);
    assert_code(&declared, 0, "declare default");
    let d_out = String::from_utf8_lossy(&declared.stdout);
    assert!(d_out.contains("enumerated 1 1 1 from 1 lists of 1 observers"), "{d_out}");
    let rev = std::fs::read_to_string(&review).unwrap();
    assert!(rev.contains("whole ") && rev.contains("acme::newlib 1 2\n"), "{rev}");
    assert!(rev.contains("entity ") && rev.contains("acme::detail::dx()"), "{rev}");
    assert!(rev.contains("local ") && rev.contains("acme::detail::ds() @ "), "{rev}");
    assert!(!rev.contains("acme::newlib::nx()"), "covered entry must not appear:\n{rev}");

    let verified = fx.slip(&[
        "verify",
        "--plan",
        &plan_id.to_string(),
        "--declared",
        s(&decl),
        "--root",
        s(&pre),
        "--post",
        s(&post),
        "--store",
        s(&store),
    ]);
    assert_code(&verified, 0, "verify default");

    // Amendment: `members acme::newlib` expands `acme::newlib` to `acme::newlib::nx()`
    // while `acme::newlib::sub` becomes whole on its own; verified!
    let text_m =
        fx.write("decl_m.txt", "relocate legacy => :: acme\nenumerate\nmembers acme::newlib\n");
    let decl_m = fx.path("out_m.decl");
    let review_m = fx.path("review_m.txt");
    let run_m = fx.slip(&[
        "declare",
        "--plan",
        &plan_id.to_string(),
        "--from",
        s(&text_m),
        "--out",
        s(&decl_m),
        "--existing-list",
        s(&review_m),
        "--owned",
        s(&pre),
        "--root",
        s(&pre),
        "--post",
        s(&post),
        "--store",
        s(&store),
    ]);
    assert_code(&run_m, 0, "declare members");
    let rev_m = std::fs::read_to_string(&review_m).unwrap();
    assert!(!rev_m.contains("acme::newlib 1 2"), "{rev_m}");
    assert!(rev_m.contains("acme::newlib::nx()"), "{rev_m}");
    assert!(rev_m.contains("whole ") && rev_m.contains("acme::newlib::sub 0 1"), "{rev_m}");

    let ver_m = fx.slip(&[
        "verify",
        "--plan",
        &plan_id.to_string(),
        "--declared",
        s(&decl_m),
        "--root",
        s(&pre),
        "--post",
        s(&post),
        "--store",
        s(&store),
    ]);
    assert_code(&ver_m, 0, "verify members");
}

/// WP-172 item 10.2: The null move (identity image, table `relocate legacy => :: acme`
/// built by fields where the source tree has NO `legacy` anywhere, and through
/// `slip declare`), BOTH default and `--members-only`, verified with zero unused
/// existing entries in section 34 (`existing_use`).
/// Also sweeps adversarial C++ constructs: `#include` and macro expansion,
/// templates and instantiated hidden friends, unnamed and inline namespaces,
/// nested namespaces, `static`, `const`, `using`, `static_assert`, read-only
/// dependency, and rebuilt generated header.
#[allow(clippy::too_many_lines, reason = "comprehensive null-move + adversarial C++ sweep")]
#[test]
fn wp172_item10_null_move_and_adversarial_cpp_variants() {
    let fx = Fixture::new("null-move");
    fx.write("dep/dep.h", "#pragma once\nnamespace acme { int dep_fn(); }\n");
    fx.write(
        "gen/gen.h",
        "#pragma once\nnamespace acme { namespace gen_ns { int gen_fn() { return 42; } } }\n",
    );
    fx.write("src/macros.h", "#pragma once\n#define DECL_FN(N) int N() { return 7; }\n");
    fx.write(
        "src/common.h",
        "#pragma once\n\
         #include \"../dep/dep.h\"\n\
         #include \"../gen/gen.h\"\n\
         #include \"macros.h\"\n\
         namespace other { int o_val = 1; }\n\
         namespace acme {\n\
           DECL_FN(macro_fn)\n\
           inline int inline_fn() { return 1; }\n\
           static int static_h() { return 2; }\n\
           const int k_const = 3;\n\
           using other::o_val;\n\
           static_assert(true);\n\
           template <class T> struct Box {\n\
             T v;\n\
             friend int hidden_f(Box b) { return int(b.v); }\n\
           };\n\
           inline namespace v1 {\n\
             namespace deep { int deep_f() { return 9; } }\n\
           }\n\
           namespace { int anon_h() { return 11; } }\n\
         }\n",
    );
    fx.write(
        "src/a.cpp",
        "#include \"common.h\"\n\
         namespace acme {\n\
           static int only_a() { return 10; }\n\
           int use_a() {\n\
             Box<int> bi{1}; Box<double> bd{2.0};\n\
             return dep_fn() + gen_ns::gen_fn() + macro_fn() + inline_fn() + static_h() + k_const + o_val + hidden_f(bi) + hidden_f(bd) + deep::deep_f() + anon_h() + only_a();\n\
           }\n\
         }\n",
    );
    fx.write(
        "src/b.cpp",
        "#include \"common.h\"\n\
         namespace acme {\n\
           namespace born { int b_fn() { return 20; } }\n\
           int use_b() { Box<long> bl{3}; return born::b_fn() + hidden_f(bl) + static_h() + anon_h(); }\n\
         }\n",
    );

    let db = fx.db(
        "cdb.json",
        &[
            ("src/a.cpp", "clang++ -std=c++20 -c src/a.cpp"),
            ("src/b.cpp", "clang++ -std=c++20 -c src/b.cpp"),
        ],
    );
    let store = fx.path("store");
    let src = fx.path("src");
    let dep = fx.path("dep");
    let gen_dir = fx.path("gen");

    let parsed = fx.slip(&[
        "parse",
        "--db",
        s(&db),
        "--store",
        s(&store),
        "--owned",
        s(&src),
        "--readonly",
        s(&dep),
        "--rebuilt",
        s(&gen_dir),
        "-j2",
    ]);
    assert_code(&parsed, 0, "parse");
    let plan_id = parse_hex_line(&parsed.stdout, "plan ");

    // Build rule `root | namespace | acme -> root | legacy` purely by fields
    // (the tree has NO `legacy` namespace anywhere!).
    let rule = Rule {
        parent: Parent::Root,
        kind: KeyKind::Namespace,
        name: Name::Identifier(b"acme".to_vec()),
        disc: None,
        to_parent: Parent::Root,
        to_name: Name::Identifier(b"legacy".to_vec()),
    };
    let rules = slip_model::keys::RuleTable::new(vec![rule.clone()]).unwrap();
    let own = Ownership {
        owned: vec![s(&src).as_bytes().to_vec()],
        readonly: vec![s(&dep).as_bytes().to_vec()],
        rebuilt: vec![s(&gen_dir).as_bytes().to_vec()],
    };

    let st = Store::open(&store, Access::Shared).unwrap();
    let plan = read_plan(&st, &plan_id);
    let mut blob_ids = BTreeSet::new();
    for obs in &plan.observers {
        let sh =
            Shard::from_bytes(&st.read_shard(&plan_id, Phase::Map, 0, &obs.id).unwrap().unwrap())
                .unwrap();
        for id in sh.owned_lists.unwrap().lists {
            blob_ids.insert(id);
        }
    }
    let lists: Vec<(Digest, OwnedList)> = blob_ids
        .iter()
        .map(|id| (*id, OwnedList::from_bytes(&st.read_blob(id).unwrap().unwrap()).unwrap()))
        .collect();

    for (mode, members_only) in [("default", false), ("members-only", true)] {
        let mut sp = Spaces::new();
        for (id, list) in &lists {
            sp.add(id, list).unwrap();
        }
        let decided = sp.decide(&rules, &Amend { members_only, ..Amend::default() }).unwrap();
        let mut sel = Selected::new();
        for (_, list) in &lists {
            decided.select(list, &mut sel);
        }
        let enumerated = decided.finish(vec![sel]);
        assert!(!enumerated.existing.is_empty(), "{mode}");

        let decl = Declared::new(vec![rule.clone()], vec![], vec![], vec![])
            .unwrap()
            .with_files(Some(own.clone()))
            .with_existing(enumerated.existing.clone(), enumerated.existing_local.clone())
            .unwrap();
        let decl_path = fx.path(&format!("null_{mode}.decl"));
        std::fs::write(&decl_path, decl.to_bytes()).unwrap();

        let report_path = fx.path(&format!("report_{mode}.json"));
        let verified = fx.slip(&[
            "verify",
            "--plan",
            &plan_id.to_string(),
            "--declared",
            s(&decl_path),
            "--report",
            s(&report_path),
            "--store",
            s(&store),
            "-j2",
        ]);
        assert_code(&verified, 0, &format!("null-move verify ({mode})"));

        // Verify section 34 (`existing_use`) covers EVERY entry (zero unused!).
        let mut used_ex = BTreeSet::new();
        let mut used_loc = BTreeSet::new();
        for obs in &plan.observers {
            let vsh = Shard::from_bytes(
                &st.read_shard(&plan_id, Phase::Verify, 0, &obs.id).unwrap().unwrap(),
            )
            .unwrap();
            if let Some(eu) = vsh.existing_use {
                used_ex.extend(eu.existing);
                used_loc.extend(eu.local);
            }
        }
        assert_eq!(
            used_ex.len(),
            enumerated.existing.len(),
            "{mode}: unused existing entries! used={used_ex:?}, total={}",
            enumerated.existing.len()
        );
        assert_eq!(
            used_loc.len(),
            enumerated.existing_local.len(),
            "{mode}: unused existing_local entries! used={used_loc:?}, total={}",
            enumerated.existing_local.len()
        );
    }
}

/// WP-172 item 10.3 & `v > 1` adversarial sweep:
/// Macro-divergent header (`shared.h` produces 2 distinct `OwnedList` blobs
/// across `a.cpp` and `b.cpp` — `v = 2`, different entities AND different
/// `opened` state on `acme::opt_ns`).
/// Checks byte-for-byte determinism of BOTH `DECL` and `--existing-list` across:
/// - `slip parse --owned -j 1` vs `-j 8`
/// - plan observers in normal order vs reversed order
/// - `slip declare -j 1` vs `-j 8`
///
/// Verifies that both observers verify (`Verified`). Kills mutation "the union
/// taken from the first observer that names a file".
#[allow(clippy::too_many_lines, reason = "multi-combo v>1 determinism test")]
#[test]
fn wp172_item10_v_gt_1_and_determinism() {
    let fx = Fixture::new("determinism");
    fx.write(
        "pre/shared.h",
        "#pragma once\n\
         namespace acme {\n\
           int common_fn() { return 1; }\n\
           static int common_static() { return 2; }\n\
         #ifdef MODE_A\n\
           int only_in_a_cfg() { return 10; }\n\
           static int static_a_cfg() { return 11; }\n\
         #endif\n\
         #ifdef MODE_B\n\
           int only_in_b_cfg() { return 20; }\n\
           static int static_b_cfg() { return 21; }\n\
           namespace opt_ns { int opt_fn() { return 22; } }\n\
         #endif\n\
         }\n",
    );
    fx.write(
        "pre/a.cpp",
        "#include \"shared.h\"\n\
         namespace legacy { int ga() { return 3; } }\n\
         int ua() { return acme::common_fn() + acme::common_static() + acme::only_in_a_cfg() + acme::static_a_cfg() + legacy::ga(); }\n",
    );
    fx.write(
        "pre/b.cpp",
        "#include \"shared.h\"\n\
         namespace legacy { int gb() { return 4; } }\n\
         int ub() { return acme::common_fn() + acme::common_static() + acme::only_in_b_cfg() + acme::static_b_cfg() + acme::opt_ns::opt_fn() + legacy::gb(); }\n",
    );
    // Post-image: `shared.h` unchanged, `legacy` moved to `acme`.
    fx.write("post/shared.h", &std::fs::read_to_string(fx.path("pre/shared.h")).unwrap());
    fx.write(
        "post/a.cpp",
        "#include \"shared.h\"\n\
         namespace acme { int ga() { return 3; } }\n\
         int ua() { return acme::common_fn() + acme::common_static() + acme::only_in_a_cfg() + acme::static_a_cfg() + acme::ga(); }\n",
    );
    fx.write(
        "post/b.cpp",
        "#include \"shared.h\"\n\
         namespace acme { int gb() { return 4; } }\n\
         int ub() { return acme::common_fn() + acme::common_static() + acme::only_in_b_cfg() + acme::static_b_cfg() + acme::opt_ns::opt_fn() + acme::gb(); }\n",
    );

    let db_fwd = fx.db(
        "cdb_fwd.json",
        &[
            ("pre/a.cpp", "clang++ -std=c++20 -DMODE_A -c pre/a.cpp"),
            ("pre/b.cpp", "clang++ -std=c++20 -DMODE_B -c pre/b.cpp"),
        ],
    );
    let db_rev = fx.db(
        "cdb_rev.json",
        &[
            ("pre/b.cpp", "clang++ -std=c++20 -DMODE_B -c pre/b.cpp"),
            ("pre/a.cpp", "clang++ -std=c++20 -DMODE_A -c pre/a.cpp"),
        ],
    );
    let pre = fx.path("pre");
    let post = fx.path("post");
    let text = fx.write("decl.txt", "relocate legacy => :: acme\nenumerate\n");

    let run_combo = |tag: &str, db: &Path, parse_j: &str, decl_j: &str| -> (Vec<u8>, String) {
        let store = fx.path(&format!("store_{tag}"));
        let parsed = fx.slip(&[
            "parse",
            "--db",
            s(db),
            "--store",
            s(&store),
            "--owned",
            s(&pre),
            "-j",
            parse_j,
        ]);
        assert_code(&parsed, 0, &format!("parse {tag}"));
        let plan_id = parse_hex_line(&parsed.stdout, "plan ");

        // Confirm `shared.h` truly produced 2 distinct blobs (`v = 2`).
        let st = Store::open(&store, Access::Shared).unwrap();
        let plan = read_plan(&st, &plan_id);
        let mut shared_blobs = BTreeSet::new();
        for obs in &plan.observers {
            let sh = Shard::from_bytes(
                &st.read_shard(&plan_id, Phase::Map, 0, &obs.id).unwrap().unwrap(),
            )
            .unwrap();
            for bid in sh.owned_lists.unwrap().lists {
                let list = OwnedList::from_bytes(&st.read_blob(&bid).unwrap().unwrap()).unwrap();
                if list.file.ends_with(b"/pre/shared.h") {
                    shared_blobs.insert(bid);
                }
            }
        }
        assert_eq!(shared_blobs.len(), 2, "{tag}: expected v=2 for shared.h");

        let decl = fx.path(&format!("out_{tag}.decl"));
        let review = fx.path(&format!("rev_{tag}.txt"));
        let declared = fx.slip(&[
            "declare",
            "--plan",
            &plan_id.to_string(),
            "--from",
            s(&text),
            "--out",
            s(&decl),
            "--existing-list",
            s(&review),
            "--owned",
            s(&pre),
            "--root",
            s(&pre),
            "--post",
            s(&post),
            "--store",
            s(&store),
            "-j",
            decl_j,
        ]);
        assert_code(&declared, 0, &format!("declare {tag}"));

        let verified = fx.slip(&[
            "verify",
            "--plan",
            &plan_id.to_string(),
            "--declared",
            s(&decl),
            "--root",
            s(&pre),
            "--post",
            s(&post),
            "--store",
            s(&store),
            "-j2",
        ]);
        assert_code(&verified, 0, &format!("verify {tag}"));

        let decl_bytes = std::fs::read(&decl).unwrap();
        // Strip only the `source <map_run>` line's map_run digest (which differs
        // per store run because of timestamps), keep the rest byte-for-byte!
        let rev_full = std::fs::read_to_string(&review).unwrap();
        let (first, body) = rev_full.split_once('\n').unwrap();
        assert!(first.starts_with("source ") && first.contains(" observers 2 lists "), "{first}");
        (decl_bytes, body.to_owned())
    };

    let (d_j1, r_j1) = run_combo("fwd_j1_j1", &db_fwd, "1", "1");
    let (d_j8, r_j8) = run_combo("fwd_j8_j8", &db_fwd, "8", "8");
    let (decl_rev, rev_body) = run_combo("rev_j1_j8", &db_rev, "1", "8");

    assert_eq!(d_j1, d_j8, "DECL differed between -j1 and -j8");
    assert_eq!(d_j1, decl_rev, "DECL differed with reversed observer order");
    assert_eq!(r_j1, r_j8, "review body differed between -j1 and -j8");
    assert_eq!(r_j1, rev_body, "review body differed with reversed observer order");

    // Also test same store with `slip declare -j 1` vs `-j 8`: even the `source`
    // line of `--existing-list` is 100% byte-for-byte identical!
    let store_same = fx.path("store_fwd_j1_j1");
    let st = Store::open(&store_same, Access::Shared).unwrap();
    let plan_id = st.find_plan("").unwrap()[0];
    let rev1 = fx.path("same_rev1.txt");
    let rev8 = fx.path("same_rev8.txt");
    let dec1 = fx.path("same_dec1.decl");
    let dec8 = fx.path("same_dec8.decl");
    for (j, d, r) in [("1", &dec1, &rev1), ("8", &dec8, &rev8)] {
        let out = fx.slip(&[
            "declare",
            "--plan",
            &plan_id.to_string(),
            "--from",
            s(&text),
            "--out",
            s(d),
            "--existing-list",
            s(r),
            "--owned",
            s(&pre),
            "--root",
            s(&pre),
            "--post",
            s(&post),
            "--store",
            s(&store_same),
            "-j",
            j,
        ]);
        assert_code(&out, 0, &format!("same store declare -j{j}"));
    }
    assert_eq!(std::fs::read(&dec1).unwrap(), std::fs::read(&dec8).unwrap());
    assert_eq!(std::fs::read(&rev1).unwrap(), std::fs::read(&rev8).unwrap());
}

/// WP-172 item 10.4: Every input error of item 8, verifying status 3 (or 2 for
/// usage errors) and that NOTHING is written (`--out`, `--existing-list`, and
/// `<store>/existing/` are untouched).
#[allow(clippy::too_many_lines, reason = "sweeps every item 8 error and fail-closed condition")]
#[test]
fn wp172_item10_every_input_error_writes_nothing() {
    let fx = Fixture::new("errors");
    fx.write(
        "src/a.cpp",
        "namespace acme { int x() { return 1; } }\nnamespace legacy { int g() { return 2; } }\n",
    );
    fx.write("src/b.cpp", "namespace acme { int y() { return 3; } }\n");
    fx.write("src/other_dir/c.cpp", "int z = 0;\n");

    let db = fx.db(
        "cdb.json",
        &[
            ("src/a.cpp", "clang++ -std=c++20 -c src/a.cpp"),
            ("src/b.cpp", "clang++ -std=c++20 -c src/b.cpp"),
        ],
    );
    let src = fx.path("src");
    let other_dir = fx.path("src/other_dir");
    let text = fx.write("decl.txt", "relocate legacy => :: acme\nenumerate\n");
    let text_no_enum = fx.write("decl_plain.txt", "relocate legacy => :: acme\n");

    // Helper: assert `out`, `review`, and `store/existing` do not exist after failure.
    let assert_nothing_written = |store: &Path, out: &Path, review: &Path| {
        assert!(!out.exists(), "DECL must not be written: {}", out.display());
        assert!(!review.exists(), "review must not be written: {}", review.display());
        assert!(
            !store.join("existing").exists(),
            "existing/ must not be created: {}",
            store.display()
        );
    };

    // 1. Usage errors: `--existing-list` or `--members-only` without `enumerate`.
    let store_u = fx.path("store_u");
    let p_u = fx.slip(&["plan", "--db", s(&db), "--store", s(&store_u)]);
    assert_code(&p_u, 0, "plan");
    let plan_id = parse_hex_line(&p_u.stdout, "plan ");
    let out_u = fx.path("u.decl");
    let rev_u = fx.path("u.rev");
    let r = fx.slip(&[
        "declare",
        "--plan",
        &plan_id.to_string(),
        "--from",
        s(&text_no_enum),
        "--out",
        s(&out_u),
        "--existing-list",
        s(&rev_u),
        "--owned",
        s(&src),
        "--store",
        s(&store_u),
    ]);
    assert_code(&r, 2, "--existing-list without enumerate");
    assert_nothing_written(&store_u, &out_u, &rev_u);

    let r = fx.slip(&[
        "declare",
        "--plan",
        &plan_id.to_string(),
        "--from",
        s(&text_no_enum),
        "--out",
        s(&out_u),
        "--members-only",
        "--owned",
        s(&src),
        "--store",
        s(&store_u),
    ]);
    assert_code(&r, 2, "--members-only without enumerate");
    assert_nothing_written(&store_u, &out_u, &rev_u);

    // 2. No map run in store (only `slip plan`, no `slip parse`).
    let r = fx.slip(&[
        "declare",
        "--plan",
        &plan_id.to_string(),
        "--from",
        s(&text),
        "--out",
        s(&out_u),
        "--existing-list",
        s(&rev_u),
        "--owned",
        s(&src),
        "--store",
        s(&store_u),
    ]);
    assert_code(&r, 3, "no map run");
    assert!(String::from_utf8_lossy(&r.stderr).contains("has no map run"), "{r:?}");
    assert_nothing_written(&store_u, &out_u, &rev_u);

    // 3. `ok` map shard without section 43 (`slip parse` without `--owned`).
    let store_no43 = fx.path("store_no43");
    let p = fx.slip(&["parse", "--db", s(&db), "--store", s(&store_no43)]);
    assert_code(&p, 0, "parse plain");
    let out_no43 = fx.path("no43.decl");
    let rev_no43 = fx.path("no43.rev");
    let r = fx.slip(&[
        "declare",
        "--plan",
        &plan_id.to_string(),
        "--from",
        s(&text),
        "--out",
        s(&out_no43),
        "--existing-list",
        s(&rev_no43),
        "--owned",
        s(&src),
        "--store",
        s(&store_no43),
    ]);
    assert_code(&r, 3, "no section 43");
    let err = String::from_utf8_lossy(&r.stderr);
    assert!(err.contains("has no owned lists; run slip parse with --owned"), "bad message: {err}");
    assert_nothing_written(&store_no43, &out_no43, &rev_no43);

    // 4. Mismatched `files` id (parsed with `--readonly other_dir`, declared without it).
    let store_files = fx.path("store_files");
    let p = fx.slip(&[
        "parse",
        "--db",
        s(&db),
        "--store",
        s(&store_files),
        "--owned",
        s(&src),
        "--readonly",
        s(&other_dir),
    ]);
    assert_code(&p, 0, "parse with readonly");
    let out_f = fx.path("files.decl");
    let rev_f = fx.path("files.rev");
    let r = fx.slip(&[
        "declare",
        "--plan",
        &plan_id.to_string(),
        "--from",
        s(&text),
        "--out",
        s(&out_f),
        "--existing-list",
        s(&rev_f),
        "--owned",
        s(&src),
        "--store",
        s(&store_files),
    ]);
    assert_code(&r, 3, "mismatched files id");
    let err = String::from_utf8_lossy(&r.stderr);
    let own_a = Ownership {
        owned: vec![s(&src).as_bytes().to_vec()],
        readonly: vec![s(&other_dir).as_bytes().to_vec()],
        rebuilt: vec![],
    };
    let own_b =
        Ownership { owned: vec![s(&src).as_bytes().to_vec()], readonly: vec![], rebuilt: vec![] };
    let id_a = content_digest(&own_a.to_bytes()).to_string();
    let id_b = content_digest(&own_b.to_bytes()).to_string();
    assert!(err.contains(&id_a) && err.contains(&id_b), "must name both files ids: {err}");
    assert_nothing_written(&store_files, &out_f, &rev_f);

    // 5. Missing blob, hash-mismatched blob, undecodable blob, wrong scheme blob, corrupt shard.
    let make_owned_store = |tag: &str| -> (PathBuf, Digest, Plan) {
        let st_path = fx.path(&format!("store_{tag}"));
        let p = fx.slip(&["parse", "--db", s(&db), "--store", s(&st_path), "--owned", s(&src)]);
        assert_code(&p, 0, &format!("parse {tag}"));
        let pid = parse_hex_line(&p.stdout, "plan ");
        let st = Store::open(&st_path, Access::Shared).unwrap();
        let pl = read_plan(&st, &pid);
        (st_path, pid, pl)
    };

    // 5a. Missing blob: delete `b.cpp`'s list blob -> names blob id and `b.cpp`!
    let (st_miss, pid, pl) = make_owned_store("miss");
    let st = Store::open(&st_miss, Access::Shared).unwrap();
    let obs_b = &pl.observers[1];
    let sh_b = Shard::from_bytes(&st.read_shard(&pid, Phase::Map, 0, &obs_b.id).unwrap().unwrap())
        .unwrap();
    let bid_b = sh_b.owned_lists.unwrap().lists[0];
    std::fs::remove_file(st.blob_path(&bid_b)).unwrap();
    let out_m = fx.path("miss.decl");
    let rev_m = fx.path("miss.rev");
    let r = fx.slip(&[
        "declare",
        "--plan",
        &pid.to_string(),
        "--from",
        s(&text),
        "--out",
        s(&out_m),
        "--existing-list",
        s(&rev_m),
        "--owned",
        s(&src),
        "--store",
        s(&st_miss),
    ]);
    assert_code(&r, 3, "missing blob");
    let err = String::from_utf8_lossy(&r.stderr);
    assert!(err.contains(&bid_b.to_string()) && err.contains("b.cpp"), "{err}");
    assert_nothing_written(&st_miss, &out_m, &rev_m);

    // 5b. Hash-mismatched blob: flip 1 byte on disk -> names blob id and `a.cpp`!
    let (st_hash, pid, pl) = make_owned_store("hash");
    let st = Store::open(&st_hash, Access::Shared).unwrap();
    let obs_a = &pl.observers[0];
    let sh_a = Shard::from_bytes(&st.read_shard(&pid, Phase::Map, 0, &obs_a.id).unwrap().unwrap())
        .unwrap();
    let bid_a = sh_a.owned_lists.unwrap().lists[0];
    let bpath = st.blob_path(&bid_a);
    let mut bbytes = std::fs::read(&bpath).unwrap();
    bbytes[0] ^= 0xff;
    std::fs::write(&bpath, &bbytes).unwrap();
    let out_h = fx.path("hash.decl");
    let rev_h = fx.path("hash.rev");
    let r = fx.slip(&[
        "declare",
        "--plan",
        &pid.to_string(),
        "--from",
        s(&text),
        "--out",
        s(&out_h),
        "--existing-list",
        s(&rev_h),
        "--owned",
        s(&src),
        "--store",
        s(&st_hash),
    ]);
    assert_code(&r, 3, "hash mismatch blob");
    let err = String::from_utf8_lossy(&r.stderr);
    assert!(err.contains(&bid_a.to_string()) && err.contains("a.cpp"), "{err}");
    assert_nothing_written(&st_hash, &out_h, &rev_h);

    // 5c. Undecodable blob (valid hash, garbage bytes) referenced by shard.
    let (st_baddec, pid, pl) = make_owned_store("baddec");
    let st = Store::open(&st_baddec, Access::Shared).unwrap();
    let obs_a = &pl.observers[0];
    let garbage_id = st.publish_blob(b"garbage owned list").unwrap();
    let mut sh_a =
        Shard::from_bytes(&st.read_shard(&pid, Phase::Map, 0, &obs_a.id).unwrap().unwrap())
            .unwrap();
    sh_a.owned_lists.as_mut().unwrap().lists = vec![garbage_id];
    st.publish_shard(&pid, Phase::Map, 0, &obs_a.id, &sh_a.to_bytes()).unwrap();
    let out_bd = fx.path("baddec.decl");
    let rev_bd = fx.path("baddec.rev");
    let r = fx.slip(&[
        "declare",
        "--plan",
        &pid.to_string(),
        "--from",
        s(&text),
        "--out",
        s(&out_bd),
        "--existing-list",
        s(&rev_bd),
        "--owned",
        s(&src),
        "--store",
        s(&st_baddec),
    ]);
    assert_code(&r, 3, "undecodable blob");
    let err = String::from_utf8_lossy(&r.stderr);
    assert!(err.contains(&garbage_id.to_string()) && err.contains("a.cpp"), "{err}");
    assert_nothing_written(&st_baddec, &out_bd, &rev_bd);

    // 5d. Wrong `scheme` in valid `OwnedList` blob -> status 3, names blob id!
    let (st_sch, pid, pl) = make_owned_store("scheme");
    let st = Store::open(&st_sch, Access::Shared).unwrap();
    let obs_a = &pl.observers[0];
    let bad_list = OwnedList {
        scheme: SCHEME + 1,
        file: format!("{}/a.cpp", s(&src)).into_bytes(),
        spaces: vec![Space {
            space: Key {
                kind: KeyKind::Namespace,
                parent: Parent::Root,
                name: Name::Identifier(b"acme".to_vec()),
                disc: None,
            },
            opened: true,
            wide: vec![],
            local: vec![],
        }],
    };
    let bad_id = st.publish_blob(&bad_list.to_bytes()).unwrap();
    let mut sh_a =
        Shard::from_bytes(&st.read_shard(&pid, Phase::Map, 0, &obs_a.id).unwrap().unwrap())
            .unwrap();
    sh_a.owned_lists.as_mut().unwrap().lists = vec![bad_id];
    st.publish_shard(&pid, Phase::Map, 0, &obs_a.id, &sh_a.to_bytes()).unwrap();
    let out_sc = fx.path("scheme.decl");
    let rev_sc = fx.path("scheme.rev");
    let r = fx.slip(&[
        "declare",
        "--plan",
        &pid.to_string(),
        "--from",
        s(&text),
        "--out",
        s(&out_sc),
        "--existing-list",
        s(&rev_sc),
        "--owned",
        s(&src),
        "--store",
        s(&st_sch),
    ]);
    assert_code(&r, 3, "wrong scheme");
    let err = String::from_utf8_lossy(&r.stderr);
    assert!(err.contains(&bad_id.to_string()) && err.contains("scheme"), "{err}");
    assert_nothing_written(&st_sch, &out_sc, &rev_sc);

    // 5e. Corrupt map shard bytes on disk -> status 3, nothing written!
    let (st_corrupt, pid, pl) = make_owned_store("corrupt_shard");
    let st = Store::open(&st_corrupt, Access::Shared).unwrap();
    let obs_b = &pl.observers[1];
    std::fs::write(st.shard_path(&pid, Phase::Map, 0, &obs_b.id), b"corrupt shard").unwrap();
    let out_cs = fx.path("cs.decl");
    let rev_cs = fx.path("cs.rev");
    let r = fx.slip(&[
        "declare",
        "--plan",
        &pid.to_string(),
        "--from",
        s(&text),
        "--out",
        s(&out_cs),
        "--existing-list",
        s(&rev_cs),
        "--owned",
        s(&src),
        "--store",
        s(&st_corrupt),
    ]);
    assert_code(&r, 3, "corrupt shard");
    assert_nothing_written(&st_corrupt, &out_cs, &rev_cs);
}

/// WP-172 item 10.5: Staleness guard (`<store>/existing/<declared id>`).
/// - `slip parse --owned` -> `slip declare` -> `slip verify`: OK (status 0).
/// - `slip parse --owned` again -> `slip verify`: status 3 with verbatim message,
///   NO verify job started (verify round 1 shard dir is not created).
/// - Corrupt `<store>/existing/<declared id>` -> status 3 (fail closed).
/// - Re-run `slip declare` -> `slip verify`: OK (status 0).
/// - Hand-written `DECL` (no record in `existing/`) -> `slip verify`: OK even
///   after another `slip parse`.
#[allow(clippy::too_many_lines, reason = "end-to-end staleness guard lifecycle test")]
#[test]
fn wp172_item10_staleness_guard() {
    let fx = Fixture::new("stale");
    fx.write(
        "pre/a.cpp",
        "namespace acme { int x() { return 1; } }\nnamespace legacy { int g() { return 2; } }\n",
    );
    fx.write("post/a.cpp", "namespace acme { int x() { return 1; } int g() { return 2; } }\n");

    let db = fx.db("cdb.json", &[("pre/a.cpp", "clang++ -std=c++20 -c pre/a.cpp")]);
    let store = fx.path("store");
    let pre = fx.path("pre");
    let post = fx.path("post");

    let p1 = fx.slip(&["parse", "--db", s(&db), "--store", s(&store), "--owned", s(&pre)]);
    assert_code(&p1, 0, "parse 1");
    let plan_id = parse_hex_line(&p1.stdout, "plan ");

    let text = fx.write("decl.txt", "relocate legacy => :: acme\nenumerate\n");
    let decl = fx.path("out.decl");
    let d1 = fx.slip(&[
        "declare",
        "--plan",
        &plan_id.to_string(),
        "--from",
        s(&text),
        "--out",
        s(&decl),
        "--owned",
        s(&pre),
        "--root",
        s(&pre),
        "--post",
        s(&post),
        "--store",
        s(&store),
    ]);
    assert_code(&d1, 0, "declare 1");
    let decl_id = parse_hex_line(&d1.stdout, "declared ");

    let st = Store::open(&store, Access::Shared).unwrap();
    let rec1 = ExistingRecord::from_bytes(&st.read_existing(&decl_id).unwrap().unwrap()).unwrap();

    // Fresh verify passes.
    let v1 = fx.slip(&[
        "verify",
        "--plan",
        &plan_id.to_string(),
        "--declared",
        s(&decl),
        "--root",
        s(&pre),
        "--post",
        s(&post),
        "--store",
        s(&store),
    ]);
    assert_code(&v1, 0, "verify 1");

    // Re-parse creates a new map run record.
    let p2 = fx.slip(&[
        "parse",
        "--plan",
        &plan_id.to_string(),
        "--store",
        s(&store),
        "--owned",
        s(&pre),
    ]);
    assert_code(&p2, 0, "parse 2");
    let map_run_2 =
        slip_model::formats::content_id(&st.latest_run(&plan_id, Phase::Map).unwrap().unwrap())
            .unwrap();
    assert_ne!(rec1.map_run, map_run_2);

    // Verify round 1 with stale `decl` -> status 3, verbatim message, NO job started!
    let v_stale = fx.slip(&[
        "verify",
        "--plan",
        &plan_id.to_string(),
        "--round",
        "1",
        "--declared",
        s(&decl),
        "--root",
        s(&pre),
        "--post",
        s(&post),
        "--store",
        s(&store),
    ]);
    assert_code(&v_stale, 3, "verify stale");
    let want_msg = format!(
        "slip: verify: the existing entries of {} were enumerated from map run {}; \
         the plan's latest map run is {map_run_2}; run slip declare again",
        decl.display(),
        rec1.map_run
    );
    let err = String::from_utf8_lossy(&v_stale.stderr);
    assert!(err.contains(&want_msg), "got:\n{err}\nwant:\n{want_msg}");
    assert!(
        !store.join("shards").join(plan_id.to_string()).join("verify.1").exists(),
        "no verify job may start when stale"
    );

    // Corrupt staleness record -> fail closed (status 3).
    std::fs::write(st.existing_path(&decl_id), b"corrupt").unwrap();
    let v_corrupt = fx.slip(&[
        "verify",
        "--plan",
        &plan_id.to_string(),
        "--round",
        "1",
        "--declared",
        s(&decl),
        "--root",
        s(&pre),
        "--post",
        s(&post),
        "--store",
        s(&store),
    ]);
    assert_code(&v_corrupt, 3, "verify corrupt existing record");

    // Re-declare refreshes `<store>/existing/<declared id>` -> verify succeeds!
    let d2 = fx.slip(&[
        "declare",
        "--plan",
        &plan_id.to_string(),
        "--from",
        s(&text),
        "--out",
        s(&decl),
        "--owned",
        s(&pre),
        "--root",
        s(&pre),
        "--post",
        s(&post),
        "--store",
        s(&store),
    ]);
    assert_code(&d2, 0, "declare 2");
    let v2 = fx.slip(&[
        "verify",
        "--plan",
        &plan_id.to_string(),
        "--round",
        "1",
        "--declared",
        s(&decl),
        "--root",
        s(&pre),
        "--post",
        s(&post),
        "--store",
        s(&store),
    ]);
    assert_code(&v2, 0, "verify after re-declare");

    // Hand-written `DECL` (no `enumerate` -> no record in `existing/`) runs fine
    // even after another `slip parse`.
    let text_hand = fx.write("decl_hand.txt", "relocate legacy => :: acme\nexisting acme::x()\n");
    let decl_hand = fx.path("hand.decl");
    let dh = fx.slip(&[
        "declare",
        "--plan",
        &plan_id.to_string(),
        "--from",
        s(&text_hand),
        "--out",
        s(&decl_hand),
        "--owned",
        s(&pre),
        "--root",
        s(&pre),
        "--post",
        s(&post),
        "--store",
        s(&store),
    ]);
    assert_code(&dh, 0, "declare hand");
    let p3 = fx.slip(&[
        "parse",
        "--plan",
        &plan_id.to_string(),
        "--store",
        s(&store),
        "--owned",
        s(&pre),
    ]);
    assert_code(&p3, 0, "parse 3");
    // Delete any existing record if decl_hand happened to hash to decl_id (they are identical DECLs!).
    let hand_id = parse_hex_line(&dh.stdout, "declared ");
    let _ = std::fs::remove_file(st.existing_path(&hand_id));
    let vh = fx.slip(&[
        "verify",
        "--plan",
        &plan_id.to_string(),
        "--declared",
        s(&decl_hand),
        "--root",
        s(&pre),
        "--post",
        s(&post),
        "--store",
        s(&store),
    ]);
    assert_code(&vh, 0, "verify hand-written DECL without record");
}

/// WP-172 item 10.6: Amendments (`unlisted`, `members`, `existing` normal form,
/// `created`/`kept` threaded after enumeration, and skipped non-ok/unparsed shards).
#[allow(clippy::too_many_lines, reason = "end-to-end amendments and full-plan selection test")]
#[test]
fn wp172_item10_amendments_unlisted_and_skipped_shards() {
    let fx = Fixture::new("amend");
    // Edit replaces `acme::x()` by moved `legacy::x()`, removes `acme::sub`
    // (including nested `acme::sub::inner::z()`), keeps `acme::keep_me()`, and
    // creates `acme::fresh()`. Also includes a `broken.cpp` (diagnosed shard)
    // and `unparsed.cpp` (no shard) to check `skipped` accounting.
    fx.write(
        "pre/a.cpp",
        "namespace acme {\n\
           int x() { return 1; }\n\
           int keep_me() { return 2; }\n\
           namespace sub { namespace inner { int z() { return 3; } } }\n\
           namespace newlib { int nx() { return 4; } int ny() { return 5; } }\n\
         }\n\
         namespace legacy { int x() { return 99; } }\n\
         int u() { return legacy::x() + acme::keep_me() + acme::newlib::ny(); }\n",
    );
    fx.write(
        "post/a.cpp",
        "namespace acme {\n\
           int x() { return 99; }\n\
           int keep_me() { return 2; }\n\
           int fresh() { return 7; }\n\
           namespace newlib { int ny() { return 5; } }\n\
         }\n\
         int u() { return acme::x() + acme::keep_me() + acme::newlib::ny(); }\n",
    );
    fx.write("pre/broken.cpp", "namespace acme { int bad = undeclared_sym; }\n");
    fx.write("post/broken.cpp", "namespace acme { int bad = undeclared_sym; }\n");
    fx.write("pre/unparsed.cpp", "namespace acme { int unp() { return 8; } }\n");
    fx.write("post/unparsed.cpp", "namespace acme { int unp() { return 8; } }\n");

    let db = fx.db(
        "cdb.json",
        &[
            ("pre/a.cpp", "clang++ -std=c++20 -c pre/a.cpp"),
            ("pre/broken.cpp", "clang++ -std=c++20 -c pre/broken.cpp"),
            ("pre/unparsed.cpp", "clang++ -std=c++20 -c pre/unparsed.cpp"),
        ],
    );
    let store = fx.path("store");
    let pre = fx.path("pre");
    let post = fx.path("post");

    // Parse only `a.cpp` and `broken.cpp` (so `unparsed.cpp` has NO shard,
    // `broken.cpp` has a `diagnosed` shard -> 2 skipped observers!).
    let parsed = fx.slip(&[
        "parse",
        "--db",
        s(&db),
        "--store",
        s(&store),
        "--owned",
        s(&pre),
        "--only",
        "a.cpp",
        "--only",
        "broken.cpp",
    ]);
    assert_code(&parsed, 1, "parse with broken.cpp");
    let plan_id = parse_hex_line(&parsed.stdout, "plan ");

    // Without `unlisted acme::x()`: `acme::x()` is listed as existing, so moved
    // `legacy::x()` is keyed unmapped -> mismatch!
    let text_no_un = fx.write(
        "no_un.txt",
        "relocate legacy => :: acme\n\
         enumerate\n\
         removed acme::x()\n\
         removed acme::sub\n\
         removed acme::sub::inner\n\
         removed acme::sub::inner::z()\n\
         removed acme::newlib::nx()\n\
         created acme::fresh()\n",
    );
    let decl_no_un = fx.path("no_un.decl");
    let d_no = fx.slip(&[
        "declare",
        "--plan",
        &plan_id.to_string(),
        "--from",
        s(&text_no_un),
        "--out",
        s(&decl_no_un),
        "--owned",
        s(&pre),
        "--root",
        s(&pre),
        "--post",
        s(&post),
        "--store",
        s(&store),
        "--only",
        "a.cpp",
    ]);
    assert_code(&d_no, 0, "declare without unlisted");
    let v_no = fx.slip(&[
        "verify",
        "--plan",
        &plan_id.to_string(),
        "--declared",
        s(&decl_no_un),
        "--root",
        s(&pre),
        "--post",
        s(&post),
        "--store",
        s(&store),
        "--only",
        "a.cpp",
    ]);
    assert_code(&v_no, 1, "verify without unlisted must fail");

    // With `unlisted acme::x()`, `unlisted acme::sub`, and `unlisted acme::newlib::nx()`
    // (inside born-new `acme::newlib`, automatically expanding `acme::newlib` so
    // `ny()` stays existing while `nx()` is unlisted!): verifies!
    let text_ok = fx.write(
        "ok.txt",
        "relocate legacy => :: acme\n\
         enumerate\n\
         unlisted acme::x()\n\
         unlisted acme::sub\n\
         unlisted acme::newlib::nx()\n\
         removed acme::x()\n\
         removed acme::sub\n\
         removed acme::sub::inner\n\
         removed acme::sub::inner::z()\n\
         removed acme::newlib::nx()\n\
         created acme::fresh()\n",
    );
    let decl_ok = fx.path("ok.decl");
    let rev_ok = fx.path("ok.rev");
    let d_ok = fx.slip(&[
        "declare",
        "--plan",
        &plan_id.to_string(),
        "--from",
        s(&text_ok),
        "--out",
        s(&decl_ok),
        "--existing-list",
        s(&rev_ok),
        "--owned",
        s(&pre),
        "--root",
        s(&pre),
        "--post",
        s(&post),
        "--store",
        s(&store),
        "--only",
        "a.cpp",
    ]);
    assert_code(&d_ok, 0, "declare with unlisted");
    let d_out = String::from_utf8_lossy(&d_ok.stdout);
    assert!(
        d_out.contains("from 1 lists of 1 observers, 2 without an ok map shard"),
        "expected 2 skipped observers:\n{d_out}"
    );
    let rev_text = std::fs::read_to_string(&rev_ok).unwrap();
    assert!(rev_text.contains("unlisted ") && rev_text.contains("acme::x()"), "{rev_text}");
    assert!(rev_text.contains("acme::sub\n"), "{rev_text}");
    assert!(rev_text.contains("acme::newlib::nx()"), "{rev_text}");
    assert!(rev_text.contains("entity ") && rev_text.contains("acme::newlib::ny()"), "{rev_text}");

    // `verify --only a.cpp` runs the semantic and ownership checks for `a.cpp`
    // cleanly; WP-453's closed-world ABI ledger refuses because the plan has
    // two unparsed observers (`broken.cpp`, `unparsed.cpp`) while `a.cpp`
    // changes external linkage names.
    let v_ok = fx.slip(&[
        "verify",
        "--plan",
        &plan_id.to_string(),
        "--declared",
        s(&decl_ok),
        "--root",
        s(&pre),
        "--post",
        s(&post),
        "--store",
        s(&store),
        "--only",
        "a.cpp",
    ]);
    assert_code(&v_ok, 1, "verify with unlisted");
    let v_out = String::from_utf8_lossy(&v_ok.stdout);
    assert!(v_out.contains("observer verified 1"), "{v_out}");
    assert!(v_out.contains("findings 0"), "{v_out}");
    assert!(v_out.contains("ownership observers 1 of 1 conflicts 0"), "{v_out}");
    assert!(v_out.contains("verdict not verified"), "{v_out}");

    // Also prove `slip declare --only a.cpp` reads EVERY observer of the plan
    // (not just the `--only` selection): parse `unparsed.cpp` too so `a.cpp`
    // and `unparsed.cpp` both have ok map shards, then declare with
    // `--only a.cpp` and verify `acme::unp()` from `unparsed.cpp` is enumerated!
    let parsed_all = fx.slip(&[
        "parse",
        "--plan",
        &plan_id.to_string(),
        "--store",
        s(&store),
        "--owned",
        s(&pre),
        "--only",
        "a.cpp",
        "--only",
        "unparsed.cpp",
    ]);
    assert_code(&parsed_all, 0, "parse a.cpp + unparsed.cpp");
    let decl_sel = fx.path("sel.decl");
    let rev_sel = fx.path("sel.rev");
    let d_sel = fx.slip(&[
        "declare",
        "--plan",
        &plan_id.to_string(),
        "--from",
        s(&text_ok),
        "--out",
        s(&decl_sel),
        "--existing-list",
        s(&rev_sel),
        "--owned",
        s(&pre),
        "--root",
        s(&pre),
        "--post",
        s(&post),
        "--store",
        s(&store),
        "--only",
        "a.cpp",
    ]);
    assert_code(&d_sel, 0, "declare with --only a.cpp reads full plan");
    let d_sel_out = String::from_utf8_lossy(&d_sel.stdout);
    assert!(
        d_sel_out.contains("of 2 observers, 1 without an ok map shard"),
        "must read full plan, not --only selection:\n{d_sel_out}"
    );
    let rev_sel_text = std::fs::read_to_string(&rev_sel).unwrap();
    assert!(
        rev_sel_text.contains("acme::unp()"),
        "member from non-selected observer unparsed.cpp must be enumerated:\n{rev_sel_text}"
    );
}

/// WP-172 Stage 2 / WP-180 fail-closed requirement: any `ok` map shard whose
/// owned lists were marked incomplete (`map.owned.incomplete > 0`), had
/// unkeyed owned candidates (`map.owned.unkeyed > 0`), or recorded any
/// post-`Output` ownership/inclusion cause (`map.owned.cause.* > 0`) MUST
/// fail `slip declare` closed (status 3) and write NOTHING.
#[test]
fn wp172_item10_incomplete_owned_lists_fail_closed() {
    type IncompleteCase<'a> = (&'a str, &'a [(&'a str, u64)], &'a str);
    let fx = Fixture::new("incomplete_owned");
    fx.write(
        "src/a.cpp",
        "namespace acme { int x() { return 1; } }\nnamespace legacy { int g() { return 2; } }\n",
    );
    let db = fx.db("cdb.json", &[("src/a.cpp", "clang++ -std=c++20 -c src/a.cpp")]);
    let src = fx.path("src");
    let text = fx.write("decl.txt", "relocate legacy => :: acme\nenumerate\n");

    let cases: &[IncompleteCase<'_>] = &[
        (
            "incomplete_cause",
            &[
                ("map.owned.incomplete", 1),
                ("map.owned.cause.unaccounted.owned.missing_inclusions", 1),
                ("map.owned.cause.unaccounted.owned.skipped_group", 1),
            ],
            "owned.missing_inclusions",
        ),
        ("unkeyed_only", &[("map.owned.unkeyed", 1)], "1 unkeyed"),
        ("incomplete_flag_only", &[("map.owned.incomplete", 1)], "incomplete"),
    ];

    for (tag, extra_counters, want_substr) in cases {
        let store = fx.path(&format!("store_{tag}"));
        let parsed = fx.slip(&["parse", "--db", s(&db), "--store", s(&store), "--owned", s(&src)]);
        assert_code(&parsed, 0, &format!("parse {tag}"));
        let plan_id = parse_hex_line(&parsed.stdout, "plan ");

        let st = Store::open(&store, Access::Shared).unwrap();
        let plan = read_plan(&st, &plan_id);
        let obs = &plan.observers[0];
        let mut sh =
            Shard::from_bytes(&st.read_shard(&plan_id, Phase::Map, 0, &obs.id).unwrap().unwrap())
                .unwrap();
        for &(name, value) in *extra_counters {
            if let Some(c) = sh.counters.iter_mut().find(|c| c.name == name) {
                c.value = value;
            } else {
                sh.counters.push(slip_model::Counter { name: name.to_owned(), value });
            }
        }
        sh.counters.sort_by(|a, b| a.name.cmp(&b.name));
        st.publish_shard(&plan_id, Phase::Map, 0, &obs.id, &sh.to_bytes()).unwrap();

        let out = fx.path(&format!("{tag}.decl"));
        let rev = fx.path(&format!("{tag}.rev"));
        let r = fx.slip(&[
            "declare",
            "--plan",
            &plan_id.to_string(),
            "--from",
            s(&text),
            "--out",
            s(&out),
            "--existing-list",
            s(&rev),
            "--owned",
            s(&src),
            "--store",
            s(&store),
        ]);
        assert_code(&r, 3, &format!("declare {tag}"));
        let err = String::from_utf8_lossy(&r.stderr);
        assert!(
            err.contains("incomplete owned lists") && err.contains(want_substr),
            "{tag}: unexpected stderr:\n{err}"
        );
        assert!(!out.exists(), "{tag}: DECL must not be written");
        assert!(!rev.exists(), "{tag}: review must not be written");
        assert!(!store.join("existing").exists(), "{tag}: existing/ must not be created");
    }
}

/// WP-172 Stage 2 follow-up (review S2 + Bug class 2 end-to-end variants):
/// - Case H1 (`relocate legacy => :: acme`, `relocate acme => :: modern`, `enumerate`):
///   `acme` is a produced space, so `existing` is empty (0 entries) and `verify` -> `verified`.
/// - 3-level chained move (`A -> B -> C -> D`) with nested sub-namespaces, wide
///   AND `static`/unnamed-namespace local members, `#include` header with macro
///   expansion, and `v > 1` multi-observer (`-DMODE_A` / `-DMODE_B`) -> `verified`.
/// - Produced child space inside moved parent (`X -> P`, `P::gone -> Q`) with
///   sibling `P::keep` still listed whole + sibling entity-only rule without
///   over-excluding `P` -> `verified`.
#[allow(clippy::too_many_lines, reason = "end-to-end chained-rule verification across 3 scenarios")]
#[test]
fn wp172_followup_h1_chained_rules_and_variants() {
    // 1. Exact reviewer Case H1.
    {
        let fx = Fixture::new("h1");
        fx.write(
            "pre/a.cpp",
            "namespace legacy { int z() { return 1; } int g() { return z(); } }\n\
             namespace acme { int z() { return 2; } int y() { return z(); } }\n",
        );
        fx.write(
            "post/a.cpp",
            "namespace acme { int z() { return 1; } int g() { return z(); } }\n\
             namespace modern { int z() { return 2; } int y() { return z(); } }\n",
        );
        let db = fx.db("cdb.json", &[("pre/a.cpp", "clang++ -std=c++20 -c pre/a.cpp")]);
        let store = fx.path("store");
        let pre = fx.path("pre");
        let post = fx.path("post");

        let p = fx.slip(&["parse", "--db", s(&db), "--store", s(&store), "--owned", s(&pre)]);
        assert_code(&p, 0, "H1 parse");
        let plan_id = parse_hex_line(&p.stdout, "plan ");

        let text = fx.write(
            "decl.txt",
            "relocate legacy => :: acme\nrelocate acme => :: modern\nenumerate\n",
        );
        let decl = fx.path("out.decl");
        let rev = fx.path("review.txt");
        let d = fx.slip(&[
            "declare",
            "--plan",
            &plan_id.to_string(),
            "--from",
            s(&text),
            "--out",
            s(&decl),
            "--existing-list",
            s(&rev),
            "--owned",
            s(&pre),
            "--root",
            s(&pre),
            "--post",
            s(&post),
            "--store",
            s(&store),
        ]);
        assert_code(&d, 0, "H1 declare");
        let decoded = Declared::from_bytes(&std::fs::read(&decl).unwrap()).unwrap();
        assert!(decoded.existing().is_empty(), "H1 must list no acme entries: {decoded:?}");
        assert!(decoded.existing_local().is_empty());

        let v = fx.slip(&[
            "verify",
            "--plan",
            &plan_id.to_string(),
            "--declared",
            s(&decl),
            "--root",
            s(&pre),
            "--post",
            s(&post),
            "--store",
            s(&store),
        ]);
        assert_code(&v, 0, "H1 must verify");
        assert!(String::from_utf8_lossy(&v.stdout).contains("verdict verified"));
    }

    // 2. 3-level chain (A -> B -> C -> D) + nested sub-namespaces + wide & local
    // (`static` & unnamed-namespace) + `#include` + macro expansion + `v > 1`.
    {
        let fx = Fixture::new("chain3-v2");
        fx.write(
            "pre/h.h",
            "#define DECL_FN(NAME, VAL) int NAME() { return VAL; }\n\
             namespace A { DECL_FN(fa, 1) namespace sub { static int sa() { return 10; } } }\n\
             namespace B { DECL_FN(fb, 2) namespace sub { namespace { int lb() { return 20; } } } }\n\
             namespace C { DECL_FN(fc, 3) static int sc() { return 30; } }\n\
             namespace D {\n\
               DECL_FN(fd, 4)\n\
               namespace stay { int ds() { return 40; } }\n\
             #ifdef MODE_A\n\
               int only_a() { return 41; }\n\
             #else\n\
               int only_b() { return 42; }\n\
             #endif\n\
             }\n",
        );
        fx.write(
            "pre/a.cpp",
            "#include \"h.h\"\n\
             int ua() { return A::fa() + A::sub::sa() + B::fb() + B::sub::lb() + C::fc() + C::sc() + D::fd() + D::stay::ds() + D::only_a(); }\n",
        );
        fx.write(
            "pre/b.cpp",
            "#include \"h.h\"\n\
             int ub() { return A::fa() + B::fb() + C::fc() + D::fd() + D::stay::ds() + D::only_b(); }\n",
        );
        fx.write(
            "post/h.h",
            "#define DECL_FN(NAME, VAL) int NAME() { return VAL; }\n\
             namespace B { DECL_FN(fa, 1) namespace sub { static int sa() { return 10; } } }\n\
             namespace C { DECL_FN(fb, 2) namespace sub { namespace { int lb() { return 20; } } } }\n\
             namespace D {\n\
               DECL_FN(fc, 3) static int sc() { return 30; }\n\
               DECL_FN(fd, 4)\n\
               namespace stay { int ds() { return 40; } }\n\
             #ifdef MODE_A\n\
               int only_a() { return 41; }\n\
             #else\n\
               int only_b() { return 42; }\n\
             #endif\n\
             }\n",
        );
        fx.write(
            "post/a.cpp",
            "#include \"h.h\"\n\
             int ua() { return B::fa() + B::sub::sa() + C::fb() + C::sub::lb() + D::fc() + D::sc() + D::fd() + D::stay::ds() + D::only_a(); }\n",
        );
        fx.write(
            "post/b.cpp",
            "#include \"h.h\"\n\
             int ub() { return B::fa() + C::fb() + D::fc() + D::fd() + D::stay::ds() + D::only_b(); }\n",
        );
        let db = fx.db(
            "cdb.json",
            &[
                ("pre/a.cpp", "clang++ -std=c++20 -DMODE_A -c pre/a.cpp"),
                ("pre/b.cpp", "clang++ -std=c++20 -DMODE_B -c pre/b.cpp"),
            ],
        );
        let store = fx.path("store");
        let pre = fx.path("pre");
        let post = fx.path("post");

        let p =
            fx.slip(&["parse", "--db", s(&db), "--store", s(&store), "--owned", s(&pre), "-j2"]);
        assert_code(&p, 0, "chain3 parse");
        let plan_id = parse_hex_line(&p.stdout, "plan ");

        let text = fx.write(
            "decl.txt",
            "relocate A => :: B\nrelocate B => :: C\nrelocate C => :: D\nenumerate\n",
        );
        let decl = fx.path("out.decl");
        let rev = fx.path("review.txt");
        let d = fx.slip(&[
            "declare",
            "--plan",
            &plan_id.to_string(),
            "--from",
            s(&text),
            "--out",
            s(&decl),
            "--existing-list",
            s(&rev),
            "--owned",
            s(&pre),
            "--root",
            s(&pre),
            "--post",
            s(&post),
            "--store",
            s(&store),
        ]);
        assert_code(&d, 0, "chain3 declare");
        let rev_txt = std::fs::read_to_string(&rev).unwrap();
        assert!(!rev_txt.contains("B::"), "produced B must not be listed:\n{rev_txt}");
        assert!(!rev_txt.contains("C::"), "produced C must not be listed:\n{rev_txt}");
        assert!(rev_txt.contains("whole ") && rev_txt.contains("D::stay"), "{rev_txt}");
        assert!(rev_txt.contains("D::fd()"), "{rev_txt}");
        assert!(rev_txt.contains("D::only_a()"), "{rev_txt}");
        assert!(rev_txt.contains("D::only_b()"), "{rev_txt}");

        let v = fx.slip(&[
            "verify",
            "--plan",
            &plan_id.to_string(),
            "--declared",
            s(&decl),
            "--root",
            s(&pre),
            "--post",
            s(&post),
            "--store",
            s(&store),
            "-j2",
        ]);
        assert_code(&v, 0, "chain3 verify");
        assert!(String::from_utf8_lossy(&v.stdout).contains("verdict verified"));
    }

    // 3. Produced child space inside moved parent + sibling entity-only rule
    // (sibling namespace MUST STILL be listed, and entity-only rule must NOT
    // over-exclude its enclosing namespace).
    {
        let fx = Fixture::new("child-and-entity-rule");
        fx.write(
            "pre/a.cpp",
            "namespace X { int from_x() { return 1; } }\n\
             namespace P {\n\
               int stay_p() { return 2; }\n\
               int only_one() { return 3; }\n\
               namespace keep { int k() { return 4; } }\n\
               namespace gone { int g() { return 5; } namespace deep { static int gd() { return 6; } } }\n\
             }\n\
             int u() { return X::from_x() + P::stay_p() + P::only_one() + P::keep::k() + P::gone::g() + P::gone::deep::gd(); }\n",
        );
        fx.write(
            "post/a.cpp",
            "int top_one() { return 3; }\n\
             namespace P {\n\
               int from_x() { return 1; }\n\
               int stay_p() { return 2; }\n\
               namespace keep { int k() { return 4; } }\n\
             }\n\
             namespace Q { int g() { return 5; } namespace deep { static int gd() { return 6; } } }\n\
             int u() { return P::from_x() + P::stay_p() + top_one() + P::keep::k() + Q::g() + Q::deep::gd(); }\n",
        );
        let db = fx.db("cdb.json", &[("pre/a.cpp", "clang++ -std=c++20 -c pre/a.cpp")]);
        let store = fx.path("store");
        let pre = fx.path("pre");
        let post = fx.path("post");

        let p = fx.slip(&["parse", "--db", s(&db), "--store", s(&store), "--owned", s(&pre)]);
        assert_code(&p, 0, "child-and-entity parse");
        let plan_id = parse_hex_line(&p.stdout, "plan ");

        let text = fx.write(
            "decl.txt",
            "relocate X => :: P\nrelocate P::gone => :: Q\nrelocate P::only_one() => :: top_one\nenumerate\n",
        );
        let decl = fx.path("out.decl");
        let rev = fx.path("review.txt");
        let d = fx.slip(&[
            "declare",
            "--plan",
            &plan_id.to_string(),
            "--from",
            s(&text),
            "--out",
            s(&decl),
            "--existing-list",
            s(&rev),
            "--owned",
            s(&pre),
            "--root",
            s(&pre),
            "--post",
            s(&post),
            "--store",
            s(&store),
        ]);
        assert_code(&d, 0, "child-and-entity declare");
        let rev_txt = std::fs::read_to_string(&rev).unwrap();
        assert!(rev_txt.contains("P::stay_p()"), "P must still be listed:\n{rev_txt}");
        assert!(rev_txt.contains("whole ") && rev_txt.contains("P::keep"), "{rev_txt}");
        assert!(
            !rev_txt.contains("P::gone"),
            "produced child P::gone must not be listed:\n{rev_txt}"
        );
        assert!(!rev_txt.contains("only_one"), "produced entity must not be listed:\n{rev_txt}");

        let v = fx.slip(&[
            "verify",
            "--plan",
            &plan_id.to_string(),
            "--declared",
            s(&decl),
            "--root",
            s(&pre),
            "--post",
            s(&post),
            "--store",
            s(&store),
        ]);
        assert_code(&v, 0, "child-and-entity verify");
        assert!(String::from_utf8_lossy(&v.stdout).contains("verdict verified"));
    }
}

/// WP-172 Stage 2 follow-up (review S2 I1–I3): flattening (`relocate llvm::cl => :: llvm`)
/// and expanding (`relocate outer => outer :: inner`).
/// - I1 (correct flatten): `llvm::cl` is NOT listed (neither whole nor members);
///   only `llvm::x()` and `llvm::use()` are listed; `verify` -> `verified`.
/// - I2 (forgot flatten) & I3 (partial flatten): `verify` -> `not verified`.
/// - Expanding (`outer -> outer::inner`): `outer` is not listed, while `outer::inner::keep()`
///   IS listed; `verify` -> `verified`.
#[allow(clippy::too_many_lines, reason = "tests I1, I2, I3 and expanding end-to-end")]
#[test]
fn wp172_followup_i1_i2_i3_flattening_and_expanding() {
    let pre_src = "namespace llvm { int x() { return 1; } namespace cl { int y() { return 2; } namespace detail { int w() { return 4; } } } int use() { return x() + cl::y() + cl::detail::w(); } }\n";
    let post_i1 = "namespace llvm { int x() { return 1; } int y() { return 2; } namespace detail { int w() { return 4; } } int use() { return x() + y() + detail::w(); } }\n";
    let post_i2 = pre_src;
    let post_i3 = "namespace llvm { int x() { return 1; } int y() { return 2; } namespace cl { namespace detail { int w() { return 4; } } } int use() { return x() + y() + cl::detail::w(); } }\n";

    for (tag, post_src, want_code) in [("I1", post_i1, 0), ("I2", post_i2, 1), ("I3", post_i3, 1)] {
        let fx = Fixture::new(tag);
        fx.write("pre/a.cpp", pre_src);
        fx.write("post/a.cpp", post_src);
        let db = fx.db("cdb.json", &[("pre/a.cpp", "clang++ -std=c++20 -c pre/a.cpp")]);
        let store = fx.path("store");
        let pre = fx.path("pre");
        let post = fx.path("post");

        let p = fx.slip(&["parse", "--db", s(&db), "--store", s(&store), "--owned", s(&pre)]);
        assert_code(&p, 0, &format!("{tag} parse"));
        let plan_id = parse_hex_line(&p.stdout, "plan ");

        let text = fx.write("decl.txt", "relocate llvm::cl => :: llvm\nenumerate\n");
        let decl = fx.path("out.decl");
        let rev = fx.path("review.txt");
        let d = fx.slip(&[
            "declare",
            "--plan",
            &plan_id.to_string(),
            "--from",
            s(&text),
            "--out",
            s(&decl),
            "--existing-list",
            s(&rev),
            "--owned",
            s(&pre),
            "--root",
            s(&pre),
            "--post",
            s(&post),
            "--store",
            s(&store),
        ]);
        assert_code(&d, 0, &format!("{tag} declare"));
        let rev_txt = std::fs::read_to_string(&rev).unwrap();
        assert!(
            !rev_txt.contains("llvm::cl"),
            "{tag}: source namespace llvm::cl must NOT be listed in review:\n{rev_txt}"
        );
        assert!(rev_txt.contains("llvm::x()"), "{tag}: {rev_txt}");
        assert!(rev_txt.contains("llvm::use()"), "{tag}: {rev_txt}");
        assert!(
            String::from_utf8_lossy(&d.stdout).contains("enumerated 0 2 0"),
            "{tag}: unexpected declare stdout:\n{}",
            String::from_utf8_lossy(&d.stdout)
        );

        let v = fx.slip(&[
            "verify",
            "--plan",
            &plan_id.to_string(),
            "--declared",
            s(&decl),
            "--root",
            s(&pre),
            "--post",
            s(&post),
            "--store",
            s(&store),
        ]);
        assert_code(&v, want_code, &format!("{tag} verify"));
    }

    // Expanding into child (`relocate outer => outer :: inner` with `kept outer`
    // since `outer` remains as the enclosing namespace in post): `outer::moved()`
    // is NOT listed, while `outer::inner::keep()` and `whole outer::inner::deep` ARE!
    {
        let fx = Fixture::new("expanding-child");
        fx.write(
            "pre/a.cpp",
            "namespace outer {\n\
               int moved() { return 1; }\n\
               namespace inner { int keep() { return 2; } namespace deep { int d() { return 3; } } }\n\
             }\n\
             int u() { return outer::moved() + outer::inner::keep() + outer::inner::deep::d(); }\n",
        );
        fx.write(
            "post/a.cpp",
            "namespace outer {\n\
               namespace inner {\n\
                 int moved() { return 1; }\n\
                 int keep() { return 2; }\n\
                 namespace deep { int d() { return 3; } }\n\
               }\n\
             }\n\
             int u() { return outer::inner::moved() + outer::inner::keep() + outer::inner::deep::d(); }\n",
        );
        let db = fx.db("cdb.json", &[("pre/a.cpp", "clang++ -std=c++20 -c pre/a.cpp")]);
        let store = fx.path("store");
        let pre = fx.path("pre");
        let post = fx.path("post");

        let p = fx.slip(&["parse", "--db", s(&db), "--store", s(&store), "--owned", s(&pre)]);
        assert_code(&p, 0, "expanding-child parse");
        let plan_id = parse_hex_line(&p.stdout, "plan ");

        let text = fx.write("decl.txt", "relocate outer => outer :: inner\nenumerate\n");
        let decl = fx.path("out.decl");
        let rev = fx.path("review.txt");
        let d = fx.slip(&[
            "declare",
            "--plan",
            &plan_id.to_string(),
            "--from",
            s(&text),
            "--out",
            s(&decl),
            "--existing-list",
            s(&rev),
            "--owned",
            s(&pre),
            "--root",
            s(&pre),
            "--post",
            s(&post),
            "--store",
            s(&store),
        ]);
        assert_code(&d, 0, "expanding-child declare");
        let rev_txt = std::fs::read_to_string(&rev).unwrap();
        assert!(!rev_txt.contains("outer::moved()"), "{rev_txt}");
        assert!(rev_txt.contains("outer::inner::keep()"), "{rev_txt}");
        assert!(rev_txt.contains("whole ") && rev_txt.contains("outer::inner::deep"), "{rev_txt}");

        // The observer itself has 0 findings (`observer verified 1`, proving
        // `outer::inner` and `outer::inner::deep` were enumerated while `outer`
        // was not); the run-level stale-rule check still flags `outer` because
        // `outer` remains as the enclosing namespace in post.
        let v = fx.slip(&[
            "verify",
            "--plan",
            &plan_id.to_string(),
            "--declared",
            s(&decl),
            "--root",
            s(&pre),
            "--post",
            s(&post),
            "--store",
            s(&store),
        ]);
        let v_out = String::from_utf8_lossy(&v.stdout);
        assert!(v_out.contains("observer verified 1"), "{v_out}");
        assert!(v_out.contains("findings 0 total"), "{v_out}");
    }

    // Expanding into another root (`relocate src => dst :: sub`) and multi-level
    // flattening (`relocate top::mid::leaf => :: top`).
    {
        let fx = Fixture::new("expand-other-and-flat2");
        fx.write(
            "pre/a.cpp",
            "namespace src { int ms() { return 1; } }\n\
             namespace dst { namespace sub { int ks() { return 2; } namespace deep { int kd() { return 3; } } } }\n\
             namespace top { int kt() { return 4; } namespace mid { namespace stay { int st() { return 5; } } namespace leaf { int ml() { return 6; } namespace inner { int mi() { return 7; } } } } }\n\
             int u() { return src::ms() + dst::sub::ks() + dst::sub::deep::kd() + top::kt() + top::mid::stay::st() + top::mid::leaf::ml() + top::mid::leaf::inner::mi(); }\n",
        );
        fx.write(
            "post/a.cpp",
            "namespace dst { namespace sub { int ms() { return 1; } int ks() { return 2; } namespace deep { int kd() { return 3; } } } }\n\
             namespace top { int kt() { return 4; } int ml() { return 6; } namespace inner { int mi() { return 7; } } namespace mid { namespace stay { int st() { return 5; } } } }\n\
             int u() { return dst::sub::ms() + dst::sub::ks() + dst::sub::deep::kd() + top::kt() + top::mid::stay::st() + top::ml() + top::inner::mi(); }\n",
        );
        let db = fx.db("cdb.json", &[("pre/a.cpp", "clang++ -std=c++20 -c pre/a.cpp")]);
        let store = fx.path("store");
        let pre = fx.path("pre");
        let post = fx.path("post");

        let p = fx.slip(&["parse", "--db", s(&db), "--store", s(&store), "--owned", s(&pre)]);
        assert_code(&p, 0, "expand-other-and-flat2 parse");
        let plan_id = parse_hex_line(&p.stdout, "plan ");

        let text = fx.write(
            "decl.txt",
            "relocate src => dst :: sub\nrelocate top::mid::leaf => :: top\nenumerate\n",
        );
        let decl = fx.path("out.decl");
        let rev = fx.path("review.txt");
        let d = fx.slip(&[
            "declare",
            "--plan",
            &plan_id.to_string(),
            "--from",
            s(&text),
            "--out",
            s(&decl),
            "--existing-list",
            s(&rev),
            "--owned",
            s(&pre),
            "--root",
            s(&pre),
            "--post",
            s(&post),
            "--store",
            s(&store),
        ]);
        assert_code(&d, 0, "expand-other-and-flat2 declare");
        let rev_txt = std::fs::read_to_string(&rev).unwrap();
        assert!(!rev_txt.contains("src::"), "{rev_txt}");
        assert!(!rev_txt.contains("top::mid::leaf"), "{rev_txt}");
        assert!(rev_txt.contains("dst::sub::ks()"), "{rev_txt}");
        assert!(rev_txt.contains("whole ") && rev_txt.contains("dst::sub::deep"), "{rev_txt}");
        assert!(rev_txt.contains("top::kt()"), "{rev_txt}");
        assert!(rev_txt.contains("whole ") && rev_txt.contains("top::mid::stay"), "{rev_txt}");

        let v = fx.slip(&[
            "verify",
            "--plan",
            &plan_id.to_string(),
            "--declared",
            s(&decl),
            "--root",
            s(&pre),
            "--post",
            s(&post),
            "--store",
            s(&store),
        ]);
        assert_code(&v, 0, "expand-other-and-flat2 verify");
        assert!(String::from_utf8_lossy(&v.stdout).contains("verdict verified"));
    }
}

/// WP-172 Stage 2 follow-up (review S1): end-to-end refusal of silent
/// amendments F3, F3-deep, F4, and F5 (class member, nested class member,
/// enum enumerator, global-scope, `extern "C"`), writing nothing on refusal,
/// while valid `unlisted` of a namespace & direct entity still succeeds.
#[allow(clippy::too_many_lines, reason = "tests F3, F4, F5 refusals and valid unlisted end-to-end")]
#[test]
fn wp172_followup_f3_f4_f5_silent_amendments_end_to_end() {
    let fx = Fixture::new("f3f4f5");
    fx.write(
        "pre/a.cpp",
        "int top() { return 0; }\n\
         extern \"C\" int c_fn() { return 0; }\n\
         namespace legacy { int g() { return 1; } }\n\
         namespace acme {\n\
           namespace newlib {\n\
             int q() { return 2; }\n\
             struct C { int m() { return 3; } struct Inner { int n() { return 4; } }; };\n\
             enum E { V = 1 };\n\
             namespace inner { int z() { return 5; } namespace deep { int d() { return 6; } } }\n\
           }\n\
         }\n",
    );
    fx.write(
        "post/a.cpp",
        "int top() { return 0; }\n\
         extern \"C\" int c_fn() { return 0; }\n\
         namespace acme {\n\
           int g() { return 1; }\n\
           namespace newlib {\n\
             int q() { return 2; }\n\
             struct C { int m() { return 3; } struct Inner { int n() { return 4; } }; };\n\
             enum E { V = 1 };\n\
             namespace inner { int z() { return 5; } namespace deep { int d() { return 6; } } }\n\
           }\n\
         }\n",
    );
    let db = fx.db("cdb.json", &[("pre/a.cpp", "clang++ -std=c++20 -c pre/a.cpp")]);
    let store = fx.path("store");
    let pre = fx.path("pre");
    let post = fx.path("post");

    let p = fx.slip(&["parse", "--db", s(&db), "--store", s(&store), "--owned", s(&pre)]);
    assert_code(&p, 0, "f3f4f5 parse");
    let plan_id = parse_hex_line(&p.stdout, "plan ");

    let bad_cases = [
        (
            "f3",
            "relocate legacy => :: acme\nenumerate\nexisting acme::newlib\nunlisted acme::newlib::q()\n",
            "acme::newlib",
        ),
        (
            "f3_deep",
            "relocate legacy => :: acme\nenumerate\nexisting acme::newlib\nunlisted acme::newlib::inner::z()\n",
            "acme::newlib",
        ),
        (
            "f3_depth2",
            "relocate legacy => :: acme\nenumerate\nexisting acme::newlib\nunlisted acme::newlib::inner::deep::d()\n",
            "acme::newlib",
        ),
        (
            "f4",
            "relocate legacy => :: acme\nenumerate\nexisting acme::newlib\nunlisted acme::newlib::inner\n",
            "acme::newlib",
        ),
        (
            "f4_depth2",
            "relocate legacy => :: acme\nenumerate\nexisting acme::newlib\nunlisted acme::newlib::inner::deep\n",
            "acme::newlib",
        ),
        (
            "f5_method",
            "relocate legacy => :: acme\nenumerate\nunlisted acme::newlib::C::m()\n",
            "not a direct member of a namespace",
        ),
        (
            "f5_nested_method",
            "relocate legacy => :: acme\nenumerate\nunlisted acme::newlib::C::Inner::n()\n",
            "not a direct member of a namespace",
        ),
        (
            "f5_enumerator",
            "relocate legacy => :: acme\nenumerate\nunlisted acme::newlib::V\n",
            "not a direct member of a namespace",
        ),
        ("f5_global", "relocate legacy => :: acme\nenumerate\nunlisted top()\n", "global scope"),
        (
            "f5_extern_c",
            "relocate legacy => :: acme\nenumerate\nunlisted c_fn()\n",
            "C language linkage",
        ),
    ];

    for (tag, decl_txt, want_err) in bad_cases {
        let text = fx.write(&format!("decl_{tag}.txt"), decl_txt);
        let decl = fx.path(&format!("{tag}.decl"));
        let rev = fx.path(&format!("{tag}.rev"));
        let d = fx.slip(&[
            "declare",
            "--plan",
            &plan_id.to_string(),
            "--from",
            s(&text),
            "--out",
            s(&decl),
            "--existing-list",
            s(&rev),
            "--owned",
            s(&pre),
            "--root",
            s(&pre),
            "--post",
            s(&post),
            "--store",
            s(&store),
        ]);
        assert_code(&d, 1, &format!("{tag} must be refused"));
        let stderr = String::from_utf8_lossy(&d.stderr);
        assert!(
            stderr.contains("refused") && stderr.contains(want_err),
            "{tag}: unexpected stderr:\n{stderr}"
        );
        assert!(!decl.exists(), "{tag}: DECL must not be written");
        assert!(!rev.exists(), "{tag}: review must not be written");
        assert!(!store.join("existing").exists(), "{tag}: existing/ must not be created");
    }

    // Valid `unlisted` of a namespace & direct entity (without conflicting
    // hand-written whole `existing`) succeeds and records both in review.txt.
    let ok_text = fx.write(
        "decl_ok.txt",
        "relocate legacy => :: acme\nenumerate\nunlisted acme::newlib::inner\nunlisted acme::newlib::q()\n",
    );
    let ok_decl = fx.path("ok.decl");
    let ok_rev = fx.path("ok.rev");
    let d_ok = fx.slip(&[
        "declare",
        "--plan",
        &plan_id.to_string(),
        "--from",
        s(&ok_text),
        "--out",
        s(&ok_decl),
        "--existing-list",
        s(&ok_rev),
        "--owned",
        s(&pre),
        "--root",
        s(&pre),
        "--post",
        s(&post),
        "--store",
        s(&store),
    ]);
    assert_code(&d_ok, 0, "valid unlisted must succeed");
    let rev_txt = std::fs::read_to_string(&ok_rev).unwrap();
    assert!(rev_txt.contains("unlisted ") && rev_txt.contains("acme::newlib::inner"), "{rev_txt}");
    assert!(rev_txt.contains("unlisted ") && rev_txt.contains("acme::newlib::q()"), "{rev_txt}");
    assert!(rev_txt.contains("entity ") && rev_txt.contains("acme::newlib::C"), "{rev_txt}");
}

/// WP-172 Stage 2 follow-ups round 2 (S2 & S3): end-to-end CLI verification
/// of `members` overriding `Produced` (reported on stdout and `--existing-list`),
/// wrong variants failing closed, partial flattening `FL2p`, nested and inline
/// namespaces beneath a produced space, F4 refusal, and reset at a matched
/// descendant (R3c).
#[allow(clippy::too_many_lines, reason = "end-to-end sweep of round-2 S2 and S3 variants")]
#[test]
fn wp172_round2_s2_members_overrides_produced_and_s3_reset_end_to_end() {
    let members_stdout = |out: &[u8]| -> Vec<String> {
        String::from_utf8_lossy(out)
            .lines()
            .filter(|l| l.starts_with("members "))
            .map(str::to_owned)
            .collect()
    };

    // 1. P1 chained rules + `members acme` + `unlisted acme::z()` + `kept`:
    //    wide (`y`) and local (`s`) stay in `acme`; `z`, `acme::sub::w`, and
    //    inline `acme::v1::v` move to `modern`; `legacy::g` moves to `acme`.
    //    `members acme` overrides `Produced` for `acme` alone (descendants
    //    `acme::sub` and `acme::v1` stay `Produced`).
    {
        let fx = Fixture::new("r2-p1-members");
        let pre_src = "\
namespace legacy { int g() { return 1; } }
namespace acme {
  int y() { return 2; }
  int z() { return 3; }
  static int s() { return 4; }
  namespace sub { int w() { return 5; } }
  inline namespace v1 { int v() { return 6; } }
}
namespace modern { int m() { return 7; } }
int u() { return legacy::g() + acme::y() + acme::z() + acme::s() + acme::sub::w() + acme::v1::v() + modern::m(); }
";
        let post_ok = "\
namespace acme {
  int g() { return 1; }
  int y() { return 2; }
  static int s() { return 4; }
}
namespace modern {
  int m() { return 7; }
  int z() { return 3; }
  namespace sub { int w() { return 5; } }
  inline namespace v1 { int v() { return 6; } }
}
int u() { return acme::g() + acme::y() + modern::z() + acme::s() + modern::sub::w() + modern::v1::v() + modern::m(); }
";
        // Wrong variant: forgot to move `acme::z()` to `modern::z()`.
        let post_forgot = "\
namespace acme {
  int g() { return 1; }
  int y() { return 2; }
  int z() { return 3; }
  static int s() { return 4; }
}
namespace modern {
  int m() { return 7; }
  namespace sub { int w() { return 5; } }
  inline namespace v1 { int v() { return 6; } }
}
int u() { return acme::g() + acme::y() + acme::z() + acme::s() + modern::sub::w() + modern::v1::v() + modern::m(); }
";
        fx.write("pre/a.cpp", pre_src);
        fx.write("post/a.cpp", post_ok);
        fx.write("post_forgot/a.cpp", post_forgot);
        let db = fx.db("cdb.json", &[("pre/a.cpp", "clang++ -std=c++20 -c pre/a.cpp")]);
        let store = fx.path("store");
        let pre = fx.path("pre");
        let post = fx.path("post");
        let post_f = fx.path("post_forgot");

        let p = fx.slip(&["parse", "--db", s(&db), "--store", s(&store), "--owned", s(&pre)]);
        assert_code(&p, 0, "r2-p1 parse");
        let plan_id = parse_hex_line(&p.stdout, "plan ");

        let decl_txt = "\
relocate legacy => :: acme
relocate acme => :: modern
enumerate
members acme
unlisted acme::z()
kept acme::y()
kept acme::s()
";
        let text = fx.write("decl.txt", decl_txt);
        let decl = fx.path("ok.decl");
        let rev = fx.path("ok.rev");
        let d = fx.slip(&[
            "declare",
            "--plan",
            &plan_id.to_string(),
            "--from",
            s(&text),
            "--out",
            s(&decl),
            "--existing-list",
            s(&rev),
            "--owned",
            s(&pre),
            "--root",
            s(&pre),
            "--post",
            s(&post),
            "--store",
            s(&store),
            "-j1",
        ]);
        assert_code(&d, 0, "r2-p1 declare");
        let stdout_s = String::from_utf8_lossy(&d.stdout);
        assert!(stdout_s.contains("enumerated 0 2 1"), "stdout:\n{stdout_s}");
        let mlines = members_stdout(&d.stdout);
        assert_eq!(mlines.len(), 1, "expected 1 members line on stdout:\n{stdout_s}");
        assert!(mlines[0].ends_with(" acme 2"), "stdout members line: {mlines:?}");
        let rev_txt = std::fs::read_to_string(&rev).unwrap();
        assert!(rev_txt.contains(&mlines[0]), "review must carry same members line:\n{rev_txt}");
        assert!(rev_txt.contains("entity ") && rev_txt.contains("acme::y()"), "{rev_txt}");
        assert!(rev_txt.contains("local ") && rev_txt.contains("acme::s()"), "{rev_txt}");
        assert!(rev_txt.contains("unlisted ") && rev_txt.contains("acme::z()"), "{rev_txt}");
        assert!(!rev_txt.contains("acme::sub"), "descendant sub must stay Produced:\n{rev_txt}");
        assert!(!rev_txt.contains("acme::v1"), "descendant v1 must stay Produced:\n{rev_txt}");

        // Determinism across `-j4` and `--members-only`.
        let decl_j4 = fx.path("ok_j4.decl");
        let rev_j4 = fx.path("ok_j4.rev");
        let d_j4 = fx.slip(&[
            "declare",
            "--plan",
            &plan_id.to_string(),
            "--from",
            s(&text),
            "--out",
            s(&decl_j4),
            "--existing-list",
            s(&rev_j4),
            "--members-only",
            "--owned",
            s(&pre),
            "--root",
            s(&pre),
            "--post",
            s(&post),
            "--store",
            s(&store),
            "-j4",
        ]);
        assert_code(&d_j4, 0, "r2-p1 declare j4");
        assert_eq!(std::fs::read(&decl).unwrap(), std::fs::read(&decl_j4).unwrap());
        assert_eq!(rev_txt, std::fs::read_to_string(&rev_j4).unwrap());
        assert_eq!(mlines, members_stdout(&d_j4.stdout));

        // Verify correct migration -> verified!
        let v_ok = fx.slip(&[
            "verify",
            "--plan",
            &plan_id.to_string(),
            "--declared",
            s(&decl),
            "--root",
            s(&pre),
            "--post",
            s(&post),
            "--store",
            s(&store),
        ]);
        assert_code(&v_ok, 0, "r2-p1 verify ok");
        assert!(String::from_utf8_lossy(&v_ok.stdout).contains("verdict verified"));

        // Verify wrong migration (forgot to move `z`) -> not verified!
        let v_bad = fx.slip(&[
            "verify",
            "--plan",
            &plan_id.to_string(),
            "--round",
            "1",
            "--declared",
            s(&decl),
            "--root",
            s(&pre),
            "--post",
            s(&post_f),
            "--store",
            s(&store),
        ]);
        assert_code(&v_bad, 1, "r2-p1 verify forgot z");
        assert!(String::from_utf8_lossy(&v_bad.stdout).contains("verdict not verified"));

        // `unlisted acme::z()` alone (without `members acme`) must NOT override
        // `Produced`: `acme::y()` and `acme::s()` stay unlisted, no `members`
        // line on stdout/review, and verify fails closed.
        let text_no_m = fx.write(
            "decl_no_members.txt",
            "relocate legacy => :: acme\nrelocate acme => :: modern\nenumerate\nunlisted acme::z()\n",
        );
        let decl_no_m = fx.path("no_m.decl");
        let rev_no_m = fx.path("no_m.rev");
        let d_no_m = fx.slip(&[
            "declare",
            "--plan",
            &plan_id.to_string(),
            "--from",
            s(&text_no_m),
            "--out",
            s(&decl_no_m),
            "--existing-list",
            s(&rev_no_m),
            "--owned",
            s(&pre),
            "--root",
            s(&pre),
            "--post",
            s(&post),
            "--store",
            s(&store),
        ]);
        assert_code(&d_no_m, 0, "r2-p1 no members declare");
        assert!(members_stdout(&d_no_m.stdout).is_empty());
        let rev_no_m_txt = std::fs::read_to_string(&rev_no_m).unwrap();
        assert!(!rev_no_m_txt.contains("members "), "{rev_no_m_txt}");
        assert!(!rev_no_m_txt.contains("acme::y()"), "{rev_no_m_txt}");
        let v_no_m = fx.slip(&[
            "verify",
            "--plan",
            &plan_id.to_string(),
            "--round",
            "2",
            "--declared",
            s(&decl_no_m),
            "--root",
            s(&pre),
            "--post",
            s(&post),
            "--store",
            s(&store),
        ]);
        assert_code(&v_no_m, 1, "r2-p1 no members verify");

        // `members` on non-produced target `modern` emits NO override line;
        // `members` on produced unmoved first source `legacy` emits `legacy 0`.
        let text_ml = fx.write(
            "decl_ml.txt",
            "relocate legacy => :: acme\nrelocate acme => :: modern\nenumerate\nmembers modern\nmembers legacy\n",
        );
        let decl_ml = fx.path("ml.decl");
        let rev_ml = fx.path("ml.rev");
        let d_ml = fx.slip(&[
            "declare",
            "--plan",
            &plan_id.to_string(),
            "--from",
            s(&text_ml),
            "--out",
            s(&decl_ml),
            "--existing-list",
            s(&rev_ml),
            "--owned",
            s(&pre),
            "--root",
            s(&pre),
            "--post",
            s(&post),
            "--store",
            s(&store),
        ]);
        assert_code(&d_ml, 0, "r2-p1 members legacy+modern");
        let mlines_ml = members_stdout(&d_ml.stdout);
        assert_eq!(mlines_ml.len(), 1, "{mlines_ml:?}");
        assert!(mlines_ml[0].ends_with(" legacy 0"), "{mlines_ml:?}");
        let rev_ml_txt = std::fs::read_to_string(&rev_ml).unwrap();
        assert!(rev_ml_txt.contains(&mlines_ml[0]), "{rev_ml_txt}");
        assert!(!rev_ml_txt.contains("members ") || rev_ml_txt.matches("members ").count() == 1);

        // F4 refusal on a produced space (`existing acme::sub` + `members acme::sub`):
        // refused with nothing written.
        let text_conflict = fx.write(
            "decl_f4.txt",
            "relocate legacy => :: acme\nrelocate acme => :: modern\nenumerate\nexisting acme::sub\nmembers acme::sub\n",
        );
        let decl_conflict = fx.path("f4.decl");
        let rev_conflict = fx.path("f4.rev");
        let out_conflict = fx.slip(&[
            "declare",
            "--plan",
            &plan_id.to_string(),
            "--from",
            s(&text_conflict),
            "--out",
            s(&decl_conflict),
            "--existing-list",
            s(&rev_conflict),
            "--owned",
            s(&pre),
            "--root",
            s(&pre),
            "--post",
            s(&post),
            "--store",
            s(&store),
        ]);
        assert_code(&out_conflict, 1, "r2-p1 f4 refused");
        assert!(!decl_conflict.exists() && !rev_conflict.exists());
    }

    // 2. Partial flatten FL2p (`relocate llvm::cl => :: llvm`) + `members llvm::cl`
    //    + `unlisted llvm::cl::y()` + `kept llvm::cl::z()`.
    {
        let fx = Fixture::new("r2-fl2p-members");
        let pre_src = "\
namespace llvm {
  int x() { return 1; }
  namespace cl {
    int y() { return 2; }
    int z() { return 3; }
    namespace detail { int d() { return 4; } }
  }
  int use() { return x() + cl::y() + cl::z() + cl::detail::d(); }
}
";
        let post_ok = "\
namespace llvm {
  int x() { return 1; }
  int y() { return 2; }
  namespace cl { int z() { return 3; } }
  namespace detail { int d() { return 4; } }
  int use() { return x() + y() + cl::z() + detail::d(); }
}
";
        let post_bad = "\
namespace llvm {
  int x() { return 1; }
  namespace cl {
    int y() { return 2; }
    int z() { return 3; }
  }
  namespace detail { int d() { return 4; } }
  int use() { return x() + cl::y() + cl::z() + detail::d(); }
}
";
        fx.write("pre/a.cpp", pre_src);
        fx.write("post/a.cpp", post_ok);
        fx.write("post_bad/a.cpp", post_bad);
        let db = fx.db("cdb.json", &[("pre/a.cpp", "clang++ -std=c++20 -c pre/a.cpp")]);
        let store = fx.path("store");
        let pre = fx.path("pre");
        let post = fx.path("post");
        let post_b = fx.path("post_bad");

        let p = fx.slip(&["parse", "--db", s(&db), "--store", s(&store), "--owned", s(&pre)]);
        assert_code(&p, 0, "fl2p parse");
        let plan_id = parse_hex_line(&p.stdout, "plan ");

        let text = fx.write(
            "decl.txt",
            "relocate llvm::cl => :: llvm\nenumerate\nmembers llvm::cl\nunlisted llvm::cl::y()\nkept llvm::cl::z()\n",
        );
        let decl = fx.path("fl2p.decl");
        let rev = fx.path("fl2p.rev");
        let d = fx.slip(&[
            "declare",
            "--plan",
            &plan_id.to_string(),
            "--from",
            s(&text),
            "--out",
            s(&decl),
            "--existing-list",
            s(&rev),
            "--owned",
            s(&pre),
            "--root",
            s(&pre),
            "--post",
            s(&post),
            "--store",
            s(&store),
        ]);
        assert_code(&d, 0, "fl2p declare");
        let mlines = members_stdout(&d.stdout);
        assert_eq!(mlines.len(), 1, "{mlines:?}");
        assert!(mlines[0].ends_with(" llvm::cl 1"), "{mlines:?}");
        let rev_txt = std::fs::read_to_string(&rev).unwrap();
        assert!(rev_txt.contains(&mlines[0]), "{rev_txt}");
        assert!(rev_txt.contains("llvm::cl::z()"), "{rev_txt}");
        assert!(rev_txt.contains("unlisted ") && rev_txt.contains("llvm::cl::y()"), "{rev_txt}");
        assert!(!rev_txt.contains("llvm::cl::detail"), "detail must stay Produced:\n{rev_txt}");

        let v_ok = fx.slip(&[
            "verify",
            "--plan",
            &plan_id.to_string(),
            "--declared",
            s(&decl),
            "--root",
            s(&pre),
            "--post",
            s(&post),
            "--store",
            s(&store),
        ]);
        assert_code(&v_ok, 0, "fl2p verify ok");
        assert!(String::from_utf8_lossy(&v_ok.stdout).contains("verdict verified"));

        let v_bad = fx.slip(&[
            "verify",
            "--plan",
            &plan_id.to_string(),
            "--round",
            "1",
            "--declared",
            s(&decl),
            "--root",
            s(&pre),
            "--post",
            s(&post_b),
            "--store",
            s(&store),
        ]);
        assert_code(&v_bad, 1, "fl2p verify bad");
        assert!(String::from_utf8_lossy(&v_bad.stdout).contains("verdict not verified"));
    }

    // 3. `members` on nested (`acme::sub`) and inline (`acme::v1`) spaces
    //    beneath a produced space `acme`: only those two spaces are listed.
    {
        let fx = Fixture::new("r2-nested-inline");
        let pre_src = "\
namespace legacy { int g() { return 1; } }
namespace acme {
  int z() { return 2; }
  namespace sub { int keep() { return 3; } int gone() { return 4; } }
  inline namespace v1 { int vkeep() { return 5; } }
}
int u() { return legacy::g() + acme::z() + acme::sub::keep() + acme::sub::gone() + acme::v1::vkeep(); }
";
        let post_ok = "\
namespace acme {
  int g() { return 1; }
  namespace sub { int keep() { return 3; } }
  inline namespace v1 { int vkeep() { return 5; } }
}
namespace modern {
  int z() { return 2; }
  namespace sub { int gone() { return 4; } }
}
int u() { return acme::g() + modern::z() + acme::sub::keep() + modern::sub::gone() + acme::v1::vkeep(); }
";
        fx.write("pre/a.cpp", pre_src);
        fx.write("post/a.cpp", post_ok);
        let db = fx.db("cdb.json", &[("pre/a.cpp", "clang++ -std=c++20 -c pre/a.cpp")]);
        let store = fx.path("store");
        let pre = fx.path("pre");
        let post = fx.path("post");

        let p = fx.slip(&["parse", "--db", s(&db), "--store", s(&store), "--owned", s(&pre)]);
        assert_code(&p, 0, "nested-inline parse");
        let plan_id = parse_hex_line(&p.stdout, "plan ");

        let text = fx.write(
            "decl.txt",
            "relocate legacy => :: acme\nrelocate acme => :: modern\nenumerate\nmembers acme::v1\nmembers acme::sub\nunlisted acme::sub::gone()\nkept acme::sub::keep()\nkept acme::v1::vkeep()\n",
        );
        let decl = fx.path("ni.decl");
        let rev = fx.path("ni.rev");
        let d = fx.slip(&[
            "declare",
            "--plan",
            &plan_id.to_string(),
            "--from",
            s(&text),
            "--out",
            s(&decl),
            "--existing-list",
            s(&rev),
            "--owned",
            s(&pre),
            "--root",
            s(&pre),
            "--post",
            s(&post),
            "--store",
            s(&store),
        ]);
        assert_code(&d, 0, "nested-inline declare");
        let mlines = members_stdout(&d.stdout);
        assert_eq!(mlines.len(), 2, "{mlines:?}");
        assert!(mlines[0].ends_with(" acme::sub 1"), "{mlines:?}");
        assert!(mlines[1].ends_with(" acme::v1 1"), "{mlines:?}");
        let rev_txt = std::fs::read_to_string(&rev).unwrap();
        assert!(!rev_txt.contains("acme::z()"), "parent acme stays Produced:\n{rev_txt}");

        let v_ok = fx.slip(&[
            "verify",
            "--plan",
            &plan_id.to_string(),
            "--declared",
            s(&decl),
            "--root",
            s(&pre),
            "--post",
            s(&post),
            "--store",
            s(&store),
        ]);
        assert_code(&v_ok, 0, "nested-inline verify");
        assert!(String::from_utf8_lossy(&v_ok.stdout).contains("verdict verified"));
    }

    // 4. S3 reset at a matched descendant (R3c): `relocate legacy => :: acme`,
    //    `relocate acme => :: modern`, `relocate legacy2 => acme :: sub`.
    //    `acme` is Produced, while `acme::sub` is a rule's target (resets
    //    `scope_produced`): `acme::sub::y()` and `whole acme::sub::deep` are
    //    listed automatically, `members acme::sub` produces NO override line,
    //    and verify passes (while modifying `acme::sub::y()` fails).
    {
        let fx = Fixture::new("r2-r3c-reset");
        let pre_src = "\
namespace legacy { int g() { return 1; } }
namespace legacy2 { int h() { return 2; } }
namespace acme {
  int z() { return 3; }
  namespace sub {
    int y() { return 4; }
    namespace deep { int d() { return 5; } }
  }
}
int u() { return legacy::g() + legacy2::h() + acme::z() + acme::sub::y() + acme::sub::deep::d(); }
";
        let post_ok = "\
namespace acme {
  int g() { return 1; }
  namespace sub {
    int h() { return 2; }
    int y() { return 4; }
    namespace deep { int d() { return 5; } }
  }
}
namespace modern { int z() { return 3; } }
int u() { return acme::g() + acme::sub::h() + modern::z() + acme::sub::y() + acme::sub::deep::d(); }
";
        let post_bad = "\
namespace acme {
  int g() { return 1; }
  namespace sub {
    int h() { return 2; }
    int y() { return 99; }
    namespace deep { int d() { return 5; } }
  }
}
namespace modern { int z() { return 3; } }
int u() { return acme::g() + acme::sub::h() + modern::z() + acme::sub::y() + acme::sub::deep::d(); }
";
        fx.write("pre/a.cpp", pre_src);
        fx.write("post/a.cpp", post_ok);
        fx.write("post_bad/a.cpp", post_bad);
        let db = fx.db("cdb.json", &[("pre/a.cpp", "clang++ -std=c++20 -c pre/a.cpp")]);
        let store = fx.path("store");
        let pre = fx.path("pre");
        let post = fx.path("post");
        let post_b = fx.path("post_bad");

        let p = fx.slip(&["parse", "--db", s(&db), "--store", s(&store), "--owned", s(&pre)]);
        assert_code(&p, 0, "r3c parse");
        let plan_id = parse_hex_line(&p.stdout, "plan ");

        let text = fx.write(
            "decl.txt",
            "relocate legacy => :: acme\nrelocate acme => :: modern\nrelocate legacy2 => acme :: sub\nenumerate\nmembers acme::sub\nkept acme::sub::y()\nkept acme::sub::deep::d()\n",
        );
        let decl = fx.path("r3c.decl");
        let rev = fx.path("r3c.rev");
        let d = fx.slip(&[
            "declare",
            "--plan",
            &plan_id.to_string(),
            "--from",
            s(&text),
            "--out",
            s(&decl),
            "--existing-list",
            s(&rev),
            "--owned",
            s(&pre),
            "--root",
            s(&pre),
            "--post",
            s(&post),
            "--store",
            s(&store),
        ]);
        assert_code(&d, 0, "r3c declare");
        // `acme::sub` is reset (not Produced), so `members acme::sub` emits NO override line!
        assert!(
            members_stdout(&d.stdout).is_empty(),
            "stdout:\n{}",
            String::from_utf8_lossy(&d.stdout)
        );
        let rev_txt = std::fs::read_to_string(&rev).unwrap();
        assert!(!rev_txt.contains("members "), "{rev_txt}");
        assert!(!rev_txt.contains("acme::z()"), "{rev_txt}");
        assert!(rev_txt.contains("acme::sub::y()"), "{rev_txt}");
        assert!(rev_txt.contains("whole ") && rev_txt.contains("acme::sub::deep"), "{rev_txt}");

        let v_ok = fx.slip(&[
            "verify",
            "--plan",
            &plan_id.to_string(),
            "--declared",
            s(&decl),
            "--root",
            s(&pre),
            "--post",
            s(&post),
            "--store",
            s(&store),
        ]);
        assert_code(&v_ok, 0, "r3c verify ok");
        assert!(String::from_utf8_lossy(&v_ok.stdout).contains("verdict verified"));

        let v_bad = fx.slip(&[
            "verify",
            "--plan",
            &plan_id.to_string(),
            "--round",
            "1",
            "--declared",
            s(&decl),
            "--root",
            s(&pre),
            "--post",
            s(&post_b),
            "--store",
            s(&store),
        ]);
        assert_code(&v_bad, 1, "r3c verify bad");
        assert!(String::from_utf8_lossy(&v_bad.stdout).contains("verdict not verified"));
    }

    // 5. Collision guard: P1 + `members acme` WITHOUT `unlisted acme::z()` when
    //    `legacy::z()` moves into `acme::z()` MUST NOT verify (fails closed).
    {
        let fx = Fixture::new("r2-p1-collision");
        fx.write(
            "pre/a.cpp",
            "namespace legacy { int z() { return 1; } }\n\
             namespace acme { int z() { return 2; } }\n\
             int u() { return legacy::z() + acme::z(); }\n",
        );
        fx.write(
            "post/a.cpp",
            "namespace acme { int z() { return 1; } }\n\
             namespace modern { int z() { return 2; } }\n\
             int u() { return acme::z() + modern::z(); }\n",
        );
        let db = fx.db("cdb.json", &[("pre/a.cpp", "clang++ -std=c++20 -c pre/a.cpp")]);
        let store = fx.path("store");
        let pre = fx.path("pre");
        let post = fx.path("post");

        let p = fx.slip(&["parse", "--db", s(&db), "--store", s(&store), "--owned", s(&pre)]);
        assert_code(&p, 0, "collision parse");
        let plan_id = parse_hex_line(&p.stdout, "plan ");

        let text = fx.write(
            "decl.txt",
            "relocate legacy => :: acme\nrelocate acme => :: modern\nenumerate\nmembers acme\n",
        );
        let decl = fx.path("col.decl");
        let d = fx.slip(&[
            "declare",
            "--plan",
            &plan_id.to_string(),
            "--from",
            s(&text),
            "--out",
            s(&decl),
            "--owned",
            s(&pre),
            "--root",
            s(&pre),
            "--post",
            s(&post),
            "--store",
            s(&store),
        ]);
        assert_code(&d, 0, "collision declare");
        let v = fx.slip(&[
            "verify",
            "--plan",
            &plan_id.to_string(),
            "--declared",
            s(&decl),
            "--root",
            s(&pre),
            "--post",
            s(&post),
            "--store",
            s(&store),
        ]);
        assert_code(&v, 1, "collision verify must fail closed");
        assert!(String::from_utf8_lossy(&v.stdout).contains("verdict not verified"));
    }
}

/// WP-180 re-check e SF-E3 (M2 end-to-end under real cause names): a real
/// read-only skipped conditional group reading an owned macro marks the owned
/// lists incomplete during `slip parse --owned` with the real counter
/// `map.owned.cause.unsupported.ownership.skipped_group_reads_owned_macro=1`
/// and `map.owned.incomplete=1`, and `slip declare` fails closed (exit 3)
/// naming that real cause and writing nothing. Control without the owned
/// `#define` succeeds (exit 0).
#[allow(clippy::too_many_lines, reason = "end-to-end M2 real pending cause + clean control")]
#[test]
fn wp180_sf_e3_m2_real_pending_cause_through_declare() {
    let fx = Fixture::new("wp180_sf_e3_m2");
    fx.write(
        "src/a.cpp",
        "#define DEP_NO_Y 1\n#include \"dep/dep.h\"\nnamespace legacy { int g() { return 2; } }\n",
    );
    fx.write("src/hidden.h", "\n");
    fx.write(
        "src/dep/dep.h",
        "#ifndef DEP_NO_Y\n#include \"../hidden.h\"\nnamespace depns { int off(); }\n#endif\n\
         namespace depns { void take(int); }\n",
    );
    let db = fx.db("cdb.json", &[("src/a.cpp", "clang++ -std=c++20 -c src/a.cpp")]);
    let src = fx.path("src");
    let dep = fx.path("src/dep");
    let text = fx.write("decl.txt", "relocate legacy => :: acme\nenumerate\n");
    let store = fx.path("store");
    let parsed = fx.slip(&[
        "parse",
        "--db",
        s(&db),
        "--store",
        s(&store),
        "--owned",
        s(&src),
        "--readonly",
        s(&dep),
    ]);
    assert_code(&parsed, 0, "parse");
    let plan_id = parse_hex_line(&parsed.stdout, "plan ");
    let st = Store::open(&store, Access::Shared).unwrap();
    let plan = read_plan(&st, &plan_id);
    let sh = Shard::from_bytes(
        &st.read_shard(&plan_id, Phase::Map, 0, &plan.observers[0].id).unwrap().unwrap(),
    )
    .unwrap();
    let counter_of = |name: &str| sh.counters.iter().find(|c| c.name == name).map(|c| c.value);
    assert_eq!(
        counter_of("map.owned.cause.unsupported.ownership.skipped_group_reads_owned_macro"),
        Some(1),
        "counters: {:?}",
        sh.counters
    );
    assert_eq!(counter_of("map.owned.incomplete"), Some(1));

    let out = fx.path("o.decl");
    let rev = fx.path("o.rev");
    let r = fx.slip(&[
        "declare",
        "--plan",
        &plan_id.to_string(),
        "--from",
        s(&text),
        "--out",
        s(&out),
        "--existing-list",
        s(&rev),
        "--owned",
        s(&src),
        "--readonly",
        s(&dep),
        "--store",
        s(&store),
    ]);
    let err = String::from_utf8_lossy(&r.stderr);
    assert_code(&r, 3, "declare must refuse incomplete owned lists");
    assert!(
        err.contains("incomplete owned lists")
            && err.contains("unsupported.ownership.skipped_group_reads_owned_macro"),
        "{err}"
    );
    assert!(!out.exists(), "DECL must not be written");
    assert!(!rev.exists(), "review must not be written");

    // Control: without the owned `#define`, the lists are complete and declare exits 0.
    fx.write("src/a.cpp", "#include \"dep/dep.h\"\nnamespace legacy { int g() { return 2; } }\n");
    let store2 = fx.path("store2");
    let parsed = fx.slip(&[
        "parse",
        "--db",
        s(&db),
        "--store",
        s(&store2),
        "--owned",
        s(&src),
        "--readonly",
        s(&dep),
    ]);
    assert_code(&parsed, 0, "parse control");
    let plan_id = parse_hex_line(&parsed.stdout, "plan ");
    let out2 = fx.path("o2.decl");
    let rev2 = fx.path("o2.rev");
    let r = fx.slip(&[
        "declare",
        "--plan",
        &plan_id.to_string(),
        "--from",
        s(&text),
        "--out",
        s(&out2),
        "--existing-list",
        s(&rev2),
        "--owned",
        s(&src),
        "--readonly",
        s(&dep),
        "--store",
        s(&store2),
    ]);
    assert_code(&r, 0, "declare control");
    assert!(out2.exists());
}

/// WP-172 Stage 2 follow-ups round 4 (SF2 & N2):
/// - SF2: pins all three empirically verified CLI behaviors for an unnamed
///   namespace inside a produced space's scope (`spec/verify.md` §2.1 limit 9):
///   1. Opting in the enclosing produced space (`members acme`) does NOT opt in
///      the nested unnamed namespace (descendants stay `Produced`) -> fails closed.
///   2. Listing the staying member by hand (`existing` + `kept`) -> `verdict verified`.
///   3. Opting in the unnamed namespace itself via its display name
///      (`members acme::(anonymous namespace)` + `kept`) -> prints `members ...
///      acme::(anonymous namespace) 1`, writes a byte-identical `DECL` to (2),
///      and `verdict verified` (while a wrong edit still fails closed).
/// - N2: pins that a moved overridden produced space whose direct members are
///   all `unlisted` (or produced) prints `members <hex> <name> 0` on both
///   stdout and `--existing-list` (`spec/verify.md` §2.3, `spec/exec.md` §8.8).
#[allow(clippy::too_many_lines, reason = "end-to-end CLI pin for round-4 SF2 and N2")]
#[test]
fn wp172_round4_sf2_unnamed_ns_in_produced_scope_and_n2_zero_entries() {
    let members_stdout = |out: &[u8]| -> Vec<String> {
        String::from_utf8_lossy(out)
            .lines()
            .filter(|l| l.starts_with("members "))
            .map(str::to_owned)
            .collect()
    };

    let fx = Fixture::new("r4-sf2-n2");
    let pre_src = "\
namespace legacy { int g() { return 1; } }
namespace acme {
  namespace { int helper() { return 2; } }
  int z() { return 3; }
}
int u() { return legacy::g() + acme::helper() + acme::z(); }
";
    let post_ok = "\
namespace acme {
  int g() { return 1; }
  namespace { int helper() { return 2; } }
}
namespace modern { int z() { return 3; } }
int u() { return acme::g() + acme::helper() + modern::z(); }
";
    let post_bad = "\
namespace acme {
  int g() { return 1; }
  namespace { int helper() { return 99; } }
}
namespace modern { int z() { return 3; } }
int u() { return acme::g() + acme::helper() + modern::z(); }
";
    fx.write("pre/a.cpp", pre_src);
    fx.write("post/a.cpp", post_ok);
    fx.write("post_bad/a.cpp", post_bad);
    let db = fx.db("cdb.json", &[("pre/a.cpp", "clang++ -std=c++20 -c pre/a.cpp")]);
    let store = fx.path("store");
    let pre = fx.path("pre");
    let post = fx.path("post");
    let post_b = fx.path("post_bad");

    let p = fx.slip(&["parse", "--db", s(&db), "--store", s(&store), "--owned", s(&pre)]);
    assert_code(&p, 0, "r4 sf2/n2 parse");
    let plan_id = parse_hex_line(&p.stdout, "plan ");

    // SF2 case 1 + N2: `members acme` + `unlisted acme::z()` opts in `acme`
    // alone (its sole direct member `acme::z()` is `unlisted`, so N2 prints
    // `members <hex> acme 0`), while nested `acme::(anonymous namespace)` stays
    // `Produced`, so `verify` fails closed (`verdict not verified`).
    let text_enclosing = fx.write(
        "decl_enclosing.txt",
        "relocate legacy => :: acme\nrelocate acme => :: modern\nenumerate\nmembers acme\nunlisted acme::z()\n",
    );
    let decl_enclosing = fx.path("enclosing.decl");
    let rev_enclosing = fx.path("enclosing.rev");
    let d_enc = fx.slip(&[
        "declare",
        "--plan",
        &plan_id.to_string(),
        "--from",
        s(&text_enclosing),
        "--out",
        s(&decl_enclosing),
        "--existing-list",
        s(&rev_enclosing),
        "--owned",
        s(&pre),
        "--root",
        s(&pre),
        "--post",
        s(&post),
        "--store",
        s(&store),
    ]);
    assert_code(&d_enc, 0, "r4 sf2/n2 enclosing members declare");
    let enc_stdout = String::from_utf8_lossy(&d_enc.stdout);
    assert!(enc_stdout.contains("enumerated 0 0 0"), "stdout:\n{enc_stdout}");
    let enc_mlines = members_stdout(&d_enc.stdout);
    assert_eq!(enc_mlines.len(), 1, "expected 1 members line:\n{enc_stdout}");
    assert!(
        enc_mlines[0].ends_with(" acme 0"),
        "N2: moved overridden `acme` with all members unlisted must print 0 entries: {enc_mlines:?}"
    );
    let rev_enc_txt = std::fs::read_to_string(&rev_enclosing).unwrap();
    assert!(rev_enc_txt.contains(&enc_mlines[0]), "review:\n{rev_enc_txt}");
    let v_enc = fx.slip(&[
        "verify",
        "--plan",
        &plan_id.to_string(),
        "--round",
        "0",
        "--declared",
        s(&decl_enclosing),
        "--root",
        s(&pre),
        "--post",
        s(&post),
        "--store",
        s(&store),
    ]);
    assert_code(&v_enc, 1, "r4 sf2 enclosing members must fail closed for unnamed child");
    assert!(String::from_utf8_lossy(&v_enc.stdout).contains("verdict not verified"));

    // SF2 case 2: hand `existing` + `kept` for the staying unnamed-namespace
    // member -> `declare` succeeds and `verify` returns `verdict verified`.
    let text_hand = fx.write(
        "decl_hand.txt",
        "relocate legacy => :: acme\nrelocate acme => :: modern\nenumerate\nexisting acme::(anonymous namespace)::helper()\nkept acme::(anonymous namespace)::helper()\n",
    );
    let decl_hand = fx.path("hand.decl");
    let rev_hand = fx.path("hand.rev");
    let d_hand = fx.slip(&[
        "declare",
        "--plan",
        &plan_id.to_string(),
        "--from",
        s(&text_hand),
        "--out",
        s(&decl_hand),
        "--existing-list",
        s(&rev_hand),
        "--owned",
        s(&pre),
        "--root",
        s(&pre),
        "--post",
        s(&post),
        "--store",
        s(&store),
    ]);
    assert_code(&d_hand, 0, "r4 sf2 hand existing declare");
    assert!(members_stdout(&d_hand.stdout).is_empty());
    let v_hand = fx.slip(&[
        "verify",
        "--plan",
        &plan_id.to_string(),
        "--round",
        "1",
        "--declared",
        s(&decl_hand),
        "--root",
        s(&pre),
        "--post",
        s(&post),
        "--store",
        s(&store),
    ]);
    assert_code(&v_hand, 0, "r4 sf2 hand existing verify");
    assert!(String::from_utf8_lossy(&v_hand.stdout).contains("verdict verified"));

    // SF2 case 3: `members acme::(anonymous namespace)` + `kept` opts in the
    // unnamed namespace itself, writes a byte-identical `DECL` to case 2,
    // prints `members <hex> acme::(anonymous namespace) 1`, and verifies cleanly
    // (while mutating `helper()`'s body still fails closed).
    let text_anon_m = fx.write(
        "decl_anon_members.txt",
        "relocate legacy => :: acme\nrelocate acme => :: modern\nenumerate\nmembers acme::(anonymous namespace)\nkept acme::(anonymous namespace)::helper()\n",
    );
    let decl_anon_m = fx.path("anon_m.decl");
    let rev_anon_m = fx.path("anon_m.rev");
    let d_anon_m = fx.slip(&[
        "declare",
        "--plan",
        &plan_id.to_string(),
        "--from",
        s(&text_anon_m),
        "--out",
        s(&decl_anon_m),
        "--existing-list",
        s(&rev_anon_m),
        "--owned",
        s(&pre),
        "--root",
        s(&pre),
        "--post",
        s(&post),
        "--store",
        s(&store),
    ]);
    assert_code(&d_anon_m, 0, "r4 sf2 members anon declare");
    let anon_mlines = members_stdout(&d_anon_m.stdout);
    assert_eq!(anon_mlines.len(), 1, "{anon_mlines:?}");
    assert!(anon_mlines[0].ends_with(" acme::(anonymous namespace) 1"), "{anon_mlines:?}");
    let rev_anon_txt = std::fs::read_to_string(&rev_anon_m).unwrap();
    assert!(rev_anon_txt.contains(&anon_mlines[0]), "{rev_anon_txt}");
    assert_eq!(
        std::fs::read(&decl_hand).unwrap(),
        std::fs::read(&decl_anon_m).unwrap(),
        "hand `existing` and `members acme::(anonymous namespace)` must write byte-identical DECL"
    );
    let v_anon_ok = fx.slip(&[
        "verify",
        "--plan",
        &plan_id.to_string(),
        "--round",
        "2",
        "--declared",
        s(&decl_anon_m),
        "--root",
        s(&pre),
        "--post",
        s(&post),
        "--store",
        s(&store),
    ]);
    assert_code(&v_anon_ok, 0, "r4 sf2 members anon verify ok");
    assert!(String::from_utf8_lossy(&v_anon_ok.stdout).contains("verdict verified"));

    let v_anon_bad = fx.slip(&[
        "verify",
        "--plan",
        &plan_id.to_string(),
        "--round",
        "3",
        "--declared",
        s(&decl_anon_m),
        "--root",
        s(&pre),
        "--post",
        s(&post_b),
        "--store",
        s(&store),
    ]);
    assert_code(&v_anon_bad, 1, "r4 sf2 members anon verify bad body");
    assert!(String::from_utf8_lossy(&v_anon_bad.stdout).contains("verdict not verified"));
}

/// PR #70 Fix Round 1 (N1): the exact space display name printed by `enumerate`
/// on stdout and in `--existing-list` (`members <16-hex> <name> <entries>` and
/// `unlisted <16-hex> <name>`) MUST round-trip verbatim back into `slip
/// declare`'s `members <printed>` and verify (`verdict verified`), for
/// `acme::(anonymous namespace)`, nested `acme::sub::(anonymous namespace)`,
/// and double-nested `acme::(anonymous namespace)::(anonymous namespace)`.
/// Also pins that the old `acme::(anonymous)` spelling is refused by `declare`
/// (kills mutant `N1-M1`).
#[allow(clippy::too_many_lines, reason = "end-to-end CLI round-trip pin for N1")]
#[test]
fn wp172_round4_fr1_n1_anonymous_namespace_printed_name_round_trips() {
    let parse_members_names = |text: &str| -> Vec<String> {
        text.lines()
            .filter_map(|l| l.strip_prefix("members "))
            .map(|rest| {
                let (_, after_key) = rest.split_once(' ').expect("members <key> <name> <entries>");
                let (name, _entries) =
                    after_key.rsplit_once(' ').expect("members <key> <name> <entries>");
                name.to_owned()
            })
            .collect()
    };
    let parse_unlisted_names = |text: &str| -> Vec<String> {
        text.lines()
            .filter_map(|l| l.strip_prefix("unlisted "))
            .map(|rest| {
                let (_, name) = rest.split_once(' ').expect("unlisted <key> <name>");
                name.to_owned()
            })
            .collect()
    };

    let fx = Fixture::new("r4-fr1-n1-rt");
    let pre_src = "\
namespace legacy { int g() { return 1; } }
namespace acme {
  namespace {
    int h1() { return 2; }
    namespace { int h2() { return 3; } }
  }
  namespace sub {
    namespace { int h3() { return 4; } }
  }
  int z() { return 5; }
}
int u() { return legacy::g() + acme::h1() + acme::h2() + acme::sub::h3() + acme::z(); }
";
    let post_src = "\
namespace acme {
  int g() { return 1; }
  namespace {
    int h1() { return 2; }
    namespace { int h2() { return 3; } }
  }
  namespace sub {
    namespace { int h3() { return 4; } }
  }
}
namespace modern { int z() { return 5; } }
int u() { return acme::g() + acme::h1() + acme::h2() + acme::sub::h3() + modern::z(); }
";
    fx.write("pre/a.cpp", pre_src);
    fx.write("post/a.cpp", post_src);
    let db = fx.db("cdb.json", &[("pre/a.cpp", "clang++ -std=c++20 -c pre/a.cpp")]);
    let store = fx.path("store");
    let pre = fx.path("pre");
    let post = fx.path("post");

    let p = fx.slip(&["parse", "--db", s(&db), "--store", s(&store), "--owned", s(&pre)]);
    assert_code(&p, 0, "n1 parse");
    let plan_id = parse_hex_line(&p.stdout, "plan ");

    // Step 1: obtain the printed names from stdout & `--existing-list` (both
    // `members` lines and an `unlisted` line for an anonymous namespace).
    let text_1 = fx.write(
        "decl_1.txt",
        "\
relocate legacy => :: acme
relocate acme => :: modern
enumerate
members acme::(anonymous namespace)
members acme::(anonymous namespace)::(anonymous namespace)
members acme::sub::(anonymous namespace)
kept acme::(anonymous namespace)::h1()
kept acme::(anonymous namespace)::(anonymous namespace)::h2()
kept acme::sub::(anonymous namespace)::h3()
",
    );
    let decl_1 = fx.path("d1.decl");
    let rev_1 = fx.path("d1.rev");
    let r1 = fx.slip(&[
        "declare",
        "--plan",
        &plan_id.to_string(),
        "--from",
        s(&text_1),
        "--out",
        s(&decl_1),
        "--existing-list",
        s(&rev_1),
        "--owned",
        s(&pre),
        "--root",
        s(&pre),
        "--post",
        s(&post),
        "--store",
        s(&store),
    ]);
    assert_code(&r1, 0, "n1 initial declare");
    let stdout_1 = String::from_utf8_lossy(&r1.stdout);
    let rev_1_txt = std::fs::read_to_string(&rev_1).unwrap();
    let stdout_names = parse_members_names(&stdout_1);
    let review_names = parse_members_names(&rev_1_txt);
    assert_eq!(stdout_names.len(), 3, "stdout:\n{stdout_1}");
    assert_eq!(stdout_names, review_names, "stdout and --existing-list must print identical names");

    // Step 2: feed the EXACT printed names from stdout/review straight back
    // into `members <printed>` and confirm `declare` + `verify` succeed with a
    // byte-identical `DECL` and `verdict verified`.
    let mut rt_decl_text =
        String::from("relocate legacy => :: acme\nrelocate acme => :: modern\nenumerate\n");
    for printed in &stdout_names {
        rt_decl_text.push_str("members ");
        rt_decl_text.push_str(printed);
        rt_decl_text.push('\n');
    }
    rt_decl_text.push_str(
        "\
kept acme::(anonymous namespace)::h1()
kept acme::(anonymous namespace)::(anonymous namespace)::h2()
kept acme::sub::(anonymous namespace)::h3()
",
    );
    let text_rt = fx.write("decl_rt.txt", &rt_decl_text);
    let decl_rt = fx.path("rt.decl");
    let rev_rt = fx.path("rt.rev");
    let r_rt = fx.slip(&[
        "declare",
        "--plan",
        &plan_id.to_string(),
        "--from",
        s(&text_rt),
        "--out",
        s(&decl_rt),
        "--existing-list",
        s(&rev_rt),
        "--owned",
        s(&pre),
        "--root",
        s(&pre),
        "--post",
        s(&post),
        "--store",
        s(&store),
    ]);
    assert_code(&r_rt, 0, "n1 round-trip declare from printed names");
    assert_eq!(
        std::fs::read(&decl_1).unwrap(),
        std::fs::read(&decl_rt).unwrap(),
        "round-tripped printed names must write byte-identical DECL"
    );
    let v_rt = fx.slip(&[
        "verify",
        "--plan",
        &plan_id.to_string(),
        "--round",
        "0",
        "--declared",
        s(&decl_rt),
        "--root",
        s(&pre),
        "--post",
        s(&post),
        "--store",
        s(&store),
    ]);
    assert_code(&v_rt, 0, "n1 round-trip verify");
    assert!(
        String::from_utf8_lossy(&v_rt.stdout).contains("verdict verified"),
        "verify stdout:\n{}",
        String::from_utf8_lossy(&v_rt.stdout)
    );

    // Step 3: also check `unlisted <key> <name>` in `--existing-list` prints
    // the round-trippable `(anonymous namespace)` spelling (using a single
    // rule `relocate legacy => :: acme` where `acme::(anonymous namespace)` is
    // enumerated and can be `unlisted`).
    let text_unl = fx.write(
        "decl_unl.txt",
        "relocate legacy => :: acme\nenumerate\nunlisted acme::sub::(anonymous namespace)\n",
    );
    let decl_unl = fx.path("unl.decl");
    let rev_unl = fx.path("unl.rev");
    let r_unl = fx.slip(&[
        "declare",
        "--plan",
        &plan_id.to_string(),
        "--from",
        s(&text_unl),
        "--out",
        s(&decl_unl),
        "--existing-list",
        s(&rev_unl),
        "--owned",
        s(&pre),
        "--root",
        s(&pre),
        "--post",
        s(&post),
        "--store",
        s(&store),
    ]);
    assert_code(&r_unl, 0, "n1 unlisted anon declare");
    let unl_txt = std::fs::read_to_string(&rev_unl).unwrap();
    let unl_names = parse_unlisted_names(&unl_txt);
    assert_eq!(
        unl_names,
        vec!["acme::sub::(anonymous namespace)".to_owned()],
        "review:\n{unl_txt}"
    );

    // Step 4: negative control — the old shortened spelling `acme::(anonymous)`
    // is refused by `slip declare`.
    let text_bad = fx.write(
        "decl_bad.txt",
        "relocate legacy => :: acme\nrelocate acme => :: modern\nenumerate\nmembers acme::(anonymous)\n",
    );
    let decl_bad = fx.path("bad.decl");
    let r_bad = fx.slip(&[
        "declare",
        "--plan",
        &plan_id.to_string(),
        "--from",
        s(&text_bad),
        "--out",
        s(&decl_bad),
        "--owned",
        s(&pre),
        "--root",
        s(&pre),
        "--post",
        s(&post),
        "--store",
        s(&store),
    ]);
    assert_ne!(r_bad.status.code(), Some(0), "old `acme::(anonymous)` spelling must be refused");
    assert!(
        String::from_utf8_lossy(&r_bad.stderr).contains("no unit"),
        "stderr:\n{}",
        String::from_utf8_lossy(&r_bad.stderr)
    );
}

// ===========================================================================
// WP-223 Part 1 — pre-existing owned destination namespaces & DECL v6
// `existing_openings` (presence-only, per-observer pre-image, written by `slip declare` only from `enumerate`).
// ===========================================================================

/// Runs `clang++-19 -std=c++20 -fsyntax-only` on a TU (if `clang++-19` is on
/// PATH, which the gate requires) and panics if the TU is not valid C++20.
fn assert_clang19_valid(dir: &Path, main_rel: &str, extra_args: &[&str]) {
    let mut cmd = oracle::oracle().compile();
    cmd.arg("-std=c++20").arg("-fsyntax-only").args(extra_args).arg(main_rel).current_dir(dir);
    match cmd.output() {
        Ok(out) => {
            assert!(
                out.status.success(),
                "clang++-19 rejected {}/{main_rel}:\n{}",
                dir.display(),
                String::from_utf8_lossy(&out.stderr)
            );
        }
        Err(e) => panic!("failed to spawn clang++-19 (gate prerequisite, WP-240): {e}"),
    }
}

/// Parses `(kind, name)` finding groups from a `slip verify --report` JSON file.
fn report_findings(report_path: &Path) -> Vec<(String, String)> {
    let bytes = std::fs::read(report_path).unwrap();
    let v = slip_model::json::parse(&bytes).unwrap();
    v.get("findings")
        .and_then(|f| f.get("groups"))
        .and_then(slip_model::json::Value::as_array)
        .unwrap_or(&[])
        .iter()
        .map(|g| {
            let s = |k: &str| {
                g.get(k).and_then(slip_model::json::Value::as_str).unwrap_or_default().to_owned()
            };
            (s("kind"), s("name"))
        })
        .collect()
}

/// Runs `slip parse --owned` -> `slip declare` -> `slip verify` on `fx` and
/// returns `(verify_output, decl_bytes, report_findings)`.
#[allow(clippy::too_many_arguments, reason = "compact test helper for WP-223 verify runs")]
fn wp223_run(
    fx: &Fixture,
    tag: &str,
    db: &Path,
    pre: &Path,
    post: &Path,
    readonly: Option<&Path>,
    decl_text: &str,
    with_owned_parse: bool,
) -> (Output, Vec<u8>, Vec<(String, String)>) {
    let store = fx.path(&format!("store-{tag}"));
    let mut parse_args = vec!["parse", "--db", s(db), "--store", s(&store)];
    if with_owned_parse {
        parse_args.extend(["--owned", s(pre)]);
        if let Some(ro) = readonly {
            parse_args.extend(["--readonly", s(ro)]);
        }
    }
    let parsed = fx.slip(&parse_args);
    assert_code(&parsed, 0, &format!("{tag}: parse"));
    let plan_id = parse_hex_line(&parsed.stdout, "plan ");

    let plan_s = plan_id.to_string();
    let txt = fx.write(&format!("decl-{tag}.txt"), decl_text);
    let decl_path = fx.path(&format!("{tag}.decl"));
    let mut decl_args = vec![
        "declare",
        "--plan",
        &plan_s,
        "--from",
        s(&txt),
        "--out",
        s(&decl_path),
        "--owned",
        s(pre),
        "--root",
        s(pre),
        "--post",
        s(post),
        "--store",
        s(&store),
    ];
    if let Some(ro) = readonly {
        decl_args.extend(["--readonly", s(ro)]);
    }
    let declared = fx.slip(&decl_args);
    assert_code(&declared, 0, &format!("{tag}: declare"));
    let decl_bytes = std::fs::read(&decl_path).unwrap();

    let rep = fx.path(&format!("rep-{tag}.json"));
    let verified = fx.slip(&[
        "verify",
        "--plan",
        &plan_id.to_string(),
        "--declared",
        s(&decl_path),
        "--root",
        s(pre),
        "--post",
        s(post),
        "--store",
        s(&store),
        "--findings",
        "100",
        "--locate",
        "100",
        "--report",
        s(&rep),
    ]);
    let findings = report_findings(&rep);
    (verified, decl_bytes, findings)
}

/// WP-223 repro + WP-144 unlisted control + negative control (`acme::d()` changed).
#[test]
fn wp223_repro_and_negative_control_with_enumerate() {
    let fx = Fixture::new("wp223-repro");
    let pre_src = "namespace acme { inline int d() { return 3; } }\n\
                   namespace legacy { inline int f() { return 1; } }\n\
                   int u() { return legacy::f() + acme::d(); }\n";
    let post_ok_src = "namespace acme { inline int d() { return 3; } }\n\
                       namespace acme { inline int f() { return 1; } }\n\
                       int u() { return acme::f() + acme::d(); }\n";
    let post_bad_src = "namespace acme { inline int d() { return 4; } }\n\
                        namespace acme { inline int f() { return 1; } }\n\
                        int u() { return acme::f() + acme::d(); }\n";
    fx.write("pre/a.cpp", pre_src);
    fx.write("post-ok/a.cpp", post_ok_src);
    fx.write("post-bad/a.cpp", post_bad_src);
    let pre = fx.path("pre");
    let post_ok = fx.path("post-ok");
    let post_bad = fx.path("post-bad");
    assert_clang19_valid(&pre, "a.cpp", &[]);
    assert_clang19_valid(&post_ok, "a.cpp", &[]);
    assert_clang19_valid(&post_bad, "a.cpp", &[]);

    let db = fx.db("cdb.json", &[("pre/a.cpp", "clang++ -std=c++20 -c pre/a.cpp")]);

    // 1. With `--owned` + `enumerate`: repro verifies (`DECL` v4, `acme::d()` in `existing`).
    let (v_ok, decl_bytes, findings) = wp223_run(
        &fx,
        "ok",
        &db,
        &pre,
        &post_ok,
        None,
        "relocate legacy => :: acme\nenumerate\n",
        true,
    );
    assert_code(&v_ok, 0, "wp223 repro with enumerate must verify");
    assert!(findings.is_empty(), "expected zero findings, got {findings:?}");
    assert_eq!(&decl_bytes[12..16], &4u32.to_le_bytes(), "populated dest stays DECL v4");
    let decl = Declared::from_bytes(&decl_bytes).unwrap();
    assert_eq!(decl.existing().len(), 1);
    assert!(decl.existing_openings().is_empty());

    // 2. WP-144 soundness control: WITHOUT `enumerate` / `existing`, unlisted owned
    //    `acme::d()` MUST still fail closed (`removed acme`, `removed acme::d()`,
    //    `added acme::d()`, `changed u()`).
    let (v_unlisted, _, f_unlisted) = wp223_run(
        &fx,
        "unlisted",
        &db,
        &pre,
        &post_ok,
        None,
        "relocate legacy => :: acme\n",
        false,
    );
    assert_code(&v_unlisted, 1, "unlisted owned acme::d() must fail closed (WP-144)");
    let got: BTreeSet<(String, String)> = f_unlisted.into_iter().collect();
    for want in
        [("removed", "acme"), ("removed", "acme::d()"), ("added", "acme::d()"), ("changed", "u()")]
    {
        assert!(
            got.contains(&(want.0.to_owned(), want.1.to_owned())),
            "missing {want:?} in {got:?}"
        );
    }

    // 3. Negative control: `acme::d()` really changes (`return 3` -> `return 4`) ->
    //    mismatch naming ONLY `acme::d()`.
    let (v_bad, _, f_bad) = wp223_run(
        &fx,
        "bad",
        &db,
        &pre,
        &post_bad,
        None,
        "relocate legacy => :: acme\nenumerate\n",
        true,
    );
    assert_code(&v_bad, 1, "changed acme::d() must mismatch");
    assert_eq!(
        f_bad,
        vec![("changed".to_owned(), "acme::d()".to_owned())],
        "negative control must name ONLY changed acme::d()"
    );
}

/// WP-223: `wb2-not-a-member-4` (empty owned pre-existing `namespace acme {}`),
/// verified via `DECL` v6 `existing_openings`, plus negative control on moved `f()`.
#[test]
#[allow(clippy::too_many_lines, reason = "end-to-end CLI parse/declare/verify + negative control")]
fn wp223_wb2_not_a_member_4_empty_owned_dest() {
    let fx = Fixture::new("wp223-wb2");
    fx.write(
        "pre/a.cpp",
        "namespace acme {}\nnamespace legacy {\ninline int f() { return 1; }\n}\n",
    );
    fx.write(
        "post/a.cpp",
        "namespace acme {}\nnamespace acme {\ninline int f() { return 1; }\n}\n",
    );
    fx.write(
        "post-bad/a.cpp",
        "namespace acme {}\nnamespace acme {\ninline int f() { return 2; }\n}\n",
    );
    let pre = fx.path("pre");
    let post = fx.path("post");
    let post_bad = fx.path("post-bad");
    assert_clang19_valid(&pre, "a.cpp", &[]);
    assert_clang19_valid(&post, "a.cpp", &[]);
    assert_clang19_valid(&post_bad, "a.cpp", &[]);

    let db = fx.db("cdb.json", &[("pre/a.cpp", "clang++ -std=c++20 -c pre/a.cpp")]);
    let store = fx.path("store");
    let parsed = fx.slip(&["parse", "--db", s(&db), "--store", s(&store), "--owned", s(&pre)]);
    assert_code(&parsed, 0, "wb2 parse");
    let plan_id = parse_hex_line(&parsed.stdout, "plan ");

    let txt = fx.write("decl.txt", "relocate legacy => :: acme\nenumerate\n");
    let decl_path = fx.path("d.decl");
    let rev_path = fx.path("d.rev");
    let declared = fx.slip(&[
        "declare",
        "--plan",
        &plan_id.to_string(),
        "--from",
        s(&txt),
        "--out",
        s(&decl_path),
        "--existing-list",
        s(&rev_path),
        "--owned",
        s(&pre),
        "--root",
        s(&pre),
        "--post",
        s(&post),
        "--store",
        s(&store),
    ]);
    assert_code(&declared, 0, "wb2 declare");
    let stdout = String::from_utf8_lossy(&declared.stdout);
    assert!(stdout.contains("existing_openings 1\n"), "stdout:\n{stdout}");

    let decl_bytes = std::fs::read(&decl_path).unwrap();
    assert_eq!(&decl_bytes[12..16], &6u32.to_le_bytes(), "empty dest writes DECL v6");
    let decl = Declared::from_bytes(&decl_bytes).unwrap();
    assert!(decl.existing().is_empty() && decl.existing_local().is_empty());
    assert_eq!(decl.existing_openings().len(), 1);
    assert_eq!(decl.existing_openings()[0].file, pre.join("a.cpp").to_str().unwrap().as_bytes());
    let rev = std::fs::read_to_string(&rev_path).unwrap();
    assert!(rev.contains("opening ") && rev.contains(" acme @ "), "review:\n{rev}");

    // Verify good post-image -> verified.
    let rep_ok = fx.path("rep-ok.json");
    let v_ok = fx.slip(&[
        "verify",
        "--plan",
        &plan_id.to_string(),
        "--declared",
        s(&decl_path),
        "--root",
        s(&pre),
        "--post",
        s(&post),
        "--store",
        s(&store),
        "--findings",
        "100",
        "--locate",
        "100",
        "--report",
        s(&rep_ok),
    ]);
    assert_code(&v_ok, 0, "wb2-not-a-member-4 must verify");
    assert!(report_findings(&rep_ok).is_empty());

    // Negative control: moved `legacy::f()` changes (`return 1` -> `return 2`) -> mismatch!
    let rep_bad = fx.path("rep-bad.json");
    let v_bad = fx.slip(&[
        "verify",
        "--plan",
        &plan_id.to_string(),
        "--declared",
        s(&decl_path),
        "--root",
        s(&pre),
        "--post",
        s(&post_bad),
        "--store",
        s(&store),
        "--round",
        "2",
        "--findings",
        "100",
        "--locate",
        "100",
        "--report",
        s(&rep_bad),
    ]);
    assert_code(&v_bad, 1, "wb2 negative control must mismatch");
    assert_eq!(report_findings(&rep_bad), vec![("changed".to_owned(), "legacy::f()".to_owned())]);
}

/// WP-223: empty nested destination `namespace acme { namespace v2 {} }` under
/// `relocate legacy => acme :: v2` verifies via `DECL` v6 `existing_openings`.
#[test]
fn wp223_empty_nested_destination_acme_v2() {
    let fx = Fixture::new("wp223-empty-nested");
    fx.write(
        "pre/a.cpp",
        "namespace acme { namespace v2 {} }\nnamespace legacy { inline int f() { return 1; } }\n",
    );
    fx.write(
        "post/a.cpp",
        "namespace acme { namespace v2 {} }\nnamespace acme::v2 { inline int f() { return 1; } }\n",
    );
    fx.write(
        "post-bad/a.cpp",
        "namespace acme { namespace v2 {} }\nnamespace acme::v2 { inline int f() { return 9; } }\n",
    );
    let pre = fx.path("pre");
    let post = fx.path("post");
    let post_bad = fx.path("post-bad");
    assert_clang19_valid(&pre, "a.cpp", &[]);
    assert_clang19_valid(&post, "a.cpp", &[]);
    assert_clang19_valid(&post_bad, "a.cpp", &[]);

    let db = fx.db("cdb.json", &[("pre/a.cpp", "clang++ -std=c++20 -c pre/a.cpp")]);
    let (v_ok, decl_bytes, findings) = wp223_run(
        &fx,
        "ok",
        &db,
        &pre,
        &post,
        None,
        "relocate legacy => acme :: v2\nenumerate\n",
        true,
    );
    assert_code(&v_ok, 0, "empty nested acme::v2 must verify");
    assert!(findings.is_empty(), "{findings:?}");
    assert_eq!(&decl_bytes[12..16], &6u32.to_le_bytes());
    let decl = Declared::from_bytes(&decl_bytes).unwrap();
    assert_eq!(decl.existing_openings().len(), 1);

    let (v_bad, _, f_bad) = wp223_run(
        &fx,
        "bad",
        &db,
        &pre,
        &post_bad,
        None,
        "relocate legacy => acme :: v2\nenumerate\n",
        true,
    );
    assert_code(&v_bad, 1, "empty nested negative control must mismatch");
    assert_eq!(f_bad, vec![("changed".to_owned(), "legacy::f()".to_owned())]);
}

/// WP-223 multi-observer test (kills per-namespace mutant 3):
/// - `a.cpp` has empty `namespace acme {}` + `namespace legacy { inline int f() { return 1; } }`
/// - `b.cpp` has populated `namespace acme { inline int d() { return 3; } }` + `namespace legacy { inline int g() { return 2; } }`
/// - `c.cpp` has NO `acme` at all — only `namespace legacy { inline int h() { return 4; } }`
///
/// All three verify cleanly; `c.cpp` does NOT emit `added acme`.
#[test]
fn wp223_multi_observer_empty_populated_and_absent() {
    let fx = Fixture::new("wp223-multi");
    fx.write("pre/a.cpp", "namespace acme {}\nnamespace legacy { inline int f() { return 1; } }\n");
    fx.write(
        "pre/b.cpp",
        "namespace acme { inline int d() { return 3; } }\nnamespace legacy { inline int g() { return 2; } }\n",
    );
    fx.write("pre/c.cpp", "namespace legacy { inline int h() { return 4; } }\n");

    fx.write("post/a.cpp", "namespace acme {}\nnamespace acme { inline int f() { return 1; } }\n");
    fx.write(
        "post/b.cpp",
        "namespace acme { inline int d() { return 3; } }\nnamespace acme { inline int g() { return 2; } }\n",
    );
    fx.write("post/c.cpp", "namespace acme { inline int h() { return 4; } }\n");

    let pre = fx.path("pre");
    let post = fx.path("post");
    for f in ["a.cpp", "b.cpp", "c.cpp"] {
        assert_clang19_valid(&pre, f, &[]);
        assert_clang19_valid(&post, f, &[]);
    }

    let db = fx.db(
        "cdb.json",
        &[
            ("pre/a.cpp", "clang++ -std=c++20 -c pre/a.cpp"),
            ("pre/b.cpp", "clang++ -std=c++20 -c pre/b.cpp"),
            ("pre/c.cpp", "clang++ -std=c++20 -c pre/c.cpp"),
        ],
    );
    let (v_ok, decl_bytes, findings) = wp223_run(
        &fx,
        "multi",
        &db,
        &pre,
        &post,
        None,
        "relocate legacy => :: acme\nenumerate\n",
        true,
    );
    assert_code(&v_ok, 0, "all three observers (empty, populated, absent) must verify");
    assert!(findings.is_empty(), "{findings:?}");
    assert_eq!(&decl_bytes[12..16], &6u32.to_le_bytes());
    let decl = Declared::from_bytes(&decl_bytes).unwrap();
    assert_eq!(decl.existing().len(), 1, "b.cpp's acme::d() in existing");
    assert_eq!(decl.existing_openings().len(), 1, "ONLY a.cpp in existing_openings");
    assert_eq!(decl.existing_openings()[0].file, pre.join("a.cpp").to_str().unwrap().as_bytes());
}

/// WP-223 B1a soundness guard (kills `listed`-from-`existing_openings` mutant 1):
/// 1. With `(acme, pre/a.cpp)` in `existing_openings` and `existing = []`, an
///    unlisted pre-existing `acme::x()` in `a.cpp` MUST fail closed (`removed acme::x()`,
///    `added acme::x()`), NEVER verify.
/// 2. Cross-TU ODR collision: `a.cpp` has empty `namespace acme {}` and moves
///    `legacy::x()` onto `b.cpp`'s `acme::x()` -> `not_verified` (`mismatch` in `a.cpp`)!
#[test]
#[allow(clippy::too_many_lines, reason = "direct B1a + cross-TU ODR soundness guard")]
fn wp223_b1a_guard_with_existing_openings_present() {
    // Part 1: direct B1a guard — `existing_openings` NEVER sets `listed`, so an
    // unlisted `acme::x()` in a file with `(acme, a.cpp)` in `existing_openings`
    // is still mapped away and caught as a mismatch!
    {
        let fx = Fixture::new("wp223-b1a-direct");
        fx.write(
            "pre/a.cpp",
            "namespace acme { inline int x() { return 1; } }\nnamespace legacy { inline int f() { return 2; } }\n",
        );
        fx.write(
            "post/a.cpp",
            "namespace acme { inline int x() { return 1; } }\nnamespace acme { inline int f() { return 2; } }\n",
        );
        let pre = fx.path("pre");
        let post = fx.path("post");
        let db = fx.db("cdb.json", &[("pre/a.cpp", "clang++ -std=c++20 -c pre/a.cpp")]);
        let store = fx.path("store");
        let parsed = fx.slip(&["parse", "--db", s(&db), "--store", s(&store), "--owned", s(&pre)]);
        assert_code(&parsed, 0, "b1a direct parse");
        let plan_id = parse_hex_line(&parsed.stdout, "plan ");

        // Build a DECL v6 containing ONLY `existing_openings = [(U(acme), pre/a.cpp)]`
        // (and NO `acme::x()` in `existing`).
        let txt = fx.write("decl.txt", "relocate legacy => :: acme\n");
        let base_path = fx.path("base.decl");
        let d_base = fx.slip(&[
            "declare",
            "--plan",
            &plan_id.to_string(),
            "--from",
            s(&txt),
            "--out",
            s(&base_path),
            "--owned",
            s(&pre),
            "--root",
            s(&pre),
            "--post",
            s(&post),
            "--store",
            s(&store),
        ]);
        assert_code(&d_base, 0, "b1a base declare");
        let base_decl = Declared::from_bytes(&std::fs::read(&base_path).unwrap()).unwrap();
        let acme_key = Key {
            kind: KeyKind::Namespace,
            parent: Parent::Root,
            name: Name::Identifier(b"acme".to_vec()),
            disc: None,
        }
        .id();
        let v6_decl = base_decl
            .with_existing_openings(vec![slip_model::declared::ExistingOpening {
                key: acme_key,
                file: pre.join("a.cpp").to_str().unwrap().as_bytes().to_vec(),
            }])
            .unwrap();
        let v6_path = fx.path("v6.decl");
        std::fs::write(&v6_path, v6_decl.to_bytes()).unwrap();

        let rep = fx.path("rep.json");
        let v = fx.slip(&[
            "verify",
            "--plan",
            &plan_id.to_string(),
            "--declared",
            s(&v6_path),
            "--root",
            s(&pre),
            "--post",
            s(&post),
            "--store",
            s(&store),
            "--findings",
            "100",
            "--locate",
            "100",
            "--report",
            s(&rep),
        ]);
        assert_code(
            &v,
            1,
            "unlisted acme::x() must fail closed even when acme is in existing_openings",
        );
        let findings = report_findings(&rep);
        assert!(
            findings.iter().any(|(k, n)| k == "removed" && n == "acme::x()")
                && findings.iter().any(|(k, n)| k == "added" && n == "acme::x()"),
            "expected removed/added acme::x(), got {findings:?}"
        );
    }

    // Part 2: cross-TU ODR collision with `existing_openings` present on `a.cpp`.
    {
        let fx = Fixture::new("wp223-b1a-odr");
        fx.write("pre/a.cpp", "namespace acme {}\nnamespace legacy { int x() { return 3; } }\n");
        fx.write(
            "pre/b.cpp",
            "namespace acme { int x() { return 1; } }\nnamespace legacy { int g() { return 2; } }\n",
        );
        fx.write("post/a.cpp", "namespace acme {}\nnamespace acme { int x() { return 3; } }\n");
        fx.write(
            "post/b.cpp",
            "namespace acme { int x() { return 1; } }\nnamespace acme { int g() { return 2; } }\n",
        );
        let pre = fx.path("pre");
        let post = fx.path("post");
        let db = fx.db(
            "cdb.json",
            &[
                ("pre/a.cpp", "clang++ -std=c++20 -c pre/a.cpp"),
                ("pre/b.cpp", "clang++ -std=c++20 -c pre/b.cpp"),
            ],
        );
        let (v, decl_bytes, findings) = wp223_run(
            &fx,
            "odr",
            &db,
            &pre,
            &post,
            None,
            "relocate legacy => :: acme\nenumerate\n",
            true,
        );
        assert_code(&v, 1, "cross-TU ODR collision must still fail closed");
        let decl = Declared::from_bytes(&decl_bytes).unwrap();
        assert_eq!(decl.existing_openings().len(), 1);
        assert!(
            findings.iter().any(|(k, n)| k == "removed" && n == "legacy::x()")
                && findings.iter().any(|(k, n)| k == "added" && n == "acme::x()"),
            "expected removed legacy::x() and added acme::x(), got {findings:?}"
        );
    }
}

/// WP-223: `slip declare` rejects hand-written `existing_opening` /
/// `existing_openings` lines (written by `slip declare` only from `enumerate`) and hand-written `existing acme`
/// for a rule target; a `DECL` v5 file reads unchanged and verifies cleanly.
#[test]
#[allow(clippy::too_many_lines, reason = "hand-written rejection + DECL v5 roundtrip verify")]
fn wp223_hand_written_openings_rejected_and_v5_verifies_unchanged() {
    let fx = Fixture::new("wp223-hand-v5");
    fx.write("pre/a.cpp", "namespace acme {}\nnamespace legacy { inline int f() { return 1; } }\n");
    fx.write("post/a.cpp", "namespace acme {}\nnamespace acme { inline int f() { return 1; } }\n");
    let pre = fx.path("pre");
    let post = fx.path("post");
    let db = fx.db("cdb.json", &[("pre/a.cpp", "clang++ -std=c++20 -c pre/a.cpp")]);
    let store = fx.path("store");
    let parsed = fx.slip(&["parse", "--db", s(&db), "--store", s(&store), "--owned", s(&pre)]);
    assert_code(&parsed, 0, "parse");
    let plan_id = parse_hex_line(&parsed.stdout, "plan ");

    // 1. Hand-written `existing_opening` and `existing_openings` rejected by `slip declare`.
    for kw in ["existing_opening", "existing_openings"] {
        let txt =
            fx.write(&format!("bad-{kw}.txt"), &format!("relocate legacy => :: acme\n{kw} acme\n"));
        let out_decl = fx.path(&format!("bad-{kw}.decl"));
        let r = fx.slip(&[
            "declare",
            "--plan",
            &plan_id.to_string(),
            "--from",
            s(&txt),
            "--out",
            s(&out_decl),
            "--owned",
            s(&pre),
            "--root",
            s(&pre),
            "--post",
            s(&post),
            "--store",
            s(&store),
        ]);
        assert_code(&r, 1, &format!("hand-written {kw} must be rejected"));
        let err = String::from_utf8_lossy(&r.stderr);
        assert!(err.contains("cannot be written by hand") && err.contains("enumerate"), "{err}");
        assert!(!out_decl.exists(), "must write nothing on error");
    }

    // 2. Hand-written `existing acme` (matched target namespace) is still refused.
    let txt_ex = fx.write("bad-ex.txt", "relocate legacy => :: acme\nexisting acme\n");
    let out_ex = fx.path("bad-ex.decl");
    let r_ex = fx.slip(&[
        "declare",
        "--plan",
        &plan_id.to_string(),
        "--from",
        s(&txt_ex),
        "--out",
        s(&out_ex),
        "--owned",
        s(&pre),
        "--root",
        s(&pre),
        "--post",
        s(&post),
        "--store",
        s(&store),
    ]);
    assert_code(&r_ex, 1, "hand-written existing acme must be refused");
    assert!(String::from_utf8_lossy(&r_ex.stderr).contains("cannot be listed whole in `existing`"));

    // 3. A `DECL` v5 file (with `tokens`, no `existing_openings`) reads cleanly
    //    with empty `existing_openings` and runs through `slip verify`.
    let fx5 = Fixture::new("wp223-v5-verify");
    fx5.write("pre/a.cpp", "namespace legacy { inline int f() { return 1; } }\n");
    fx5.write("post/a.cpp", "namespace acme { inline int f() { return 1; } }\n");
    let pre5 = fx5.path("pre");
    let post5 = fx5.path("post");
    let db5 = fx5.db("cdb.json", &[("pre/a.cpp", "clang++ -std=c++20 -c pre/a.cpp")]);
    let store5 = fx5.path("store");
    let p5 = fx5.slip(&["parse", "--db", s(&db5), "--store", s(&store5), "--owned", s(&pre5)]);
    assert_code(&p5, 0, "v5 parse");
    let plan5 = parse_hex_line(&p5.stdout, "plan ");
    let t5 = fx5.write("d.txt", "relocate legacy => :: acme\n");
    let d5_base = fx5.path("base.decl");
    let r5 = fx5.slip(&[
        "declare",
        "--plan",
        &plan5.to_string(),
        "--from",
        s(&t5),
        "--out",
        s(&d5_base),
        "--owned",
        s(&pre5),
        "--root",
        s(&pre5),
        "--post",
        s(&post5),
        "--store",
        s(&store5),
    ]);
    assert_code(&r5, 0, "v5 declare base");
    let v5 = Declared::from_bytes(&std::fs::read(&d5_base).unwrap()).unwrap().with_tokens(vec![
        slip_model::declared::Token {
            file: pre5.join("a.cpp").to_str().unwrap().as_bytes().to_vec(),
            lo: 0,
            hi: 3,
            was: b"old".to_vec(),
            now: b"bar".to_vec(),
        },
    ]);
    let v5_bytes = v5.to_bytes();
    assert_eq!(&v5_bytes[12..16], &5u32.to_le_bytes());
    let decoded_v5 = Declared::from_bytes(&v5_bytes).unwrap();
    assert!(decoded_v5.existing_openings().is_empty());
    let v5_path = fx5.path("v5.decl");
    std::fs::write(&v5_path, &v5_bytes).unwrap();
    let v5_res = fx5.slip(&[
        "verify",
        "--plan",
        &plan5.to_string(),
        "--declared",
        s(&v5_path),
        "--root",
        s(&pre5),
        "--post",
        s(&post5),
        "--store",
        s(&store5),
    ]);
    assert_code(&v5_res, 0, "DECL v5 must verify unchanged with empty existing_openings");
}

/// WP-223: `wd1-ok-declared` plus all 4 mandatory WP-223 variants (with
/// `clang++-19 -std=c++20 -fsyntax-only` checks and negative soundness controls).
#[test]
#[allow(clippy::too_many_lines, reason = "all 4 WP-223 variants + wd1-ok-declared end-to-end")]
fn wp223_wd1_ok_declared_and_four_variants() {
    // 0. `wd1-ok-declared`: `inline namespace outer { namespace acme { ... } namespace legacy { ... } }`
    {
        let fx = Fixture::new("wp223-wd1");
        fx.write("pre/dep/x.h", "#pragma once\n");
        fx.write(
            "pre/h.h",
            "#pragma once\ninline namespace outer {\nnamespace acme { inline int k() { return 3; } }\nnamespace legacy {\ninline int f() { return 2; }\n}\n}\n",
        );
        fx.write("pre/a.cpp", "#include \"dep/x.h\"\n#include \"h.h\"\n");
        fx.write("post/dep/x.h", "#pragma once\n");
        fx.write(
            "post/h.h",
            "#pragma once\ninline namespace outer {\nnamespace acme { inline int k() { return 3; } }\nnamespace acme {\ninline int f() { return 2; }\n}\n}\n",
        );
        fx.write("post/a.cpp", "#include \"dep/x.h\"\n#include \"h.h\"\n");
        let pre = fx.path("pre");
        let post = fx.path("post");
        let dep = pre.join("dep");
        assert_clang19_valid(&pre, "a.cpp", &["-I."]);
        assert_clang19_valid(&post, "a.cpp", &["-I."]);
        let db = fx.db("cdb.json", &[("pre/a.cpp", "clang++ -std=c++20 -Ipre -c pre/a.cpp")]);
        let (v, _, f) = wp223_run(
            &fx,
            "wd1",
            &db,
            &pre,
            &post,
            Some(&dep),
            "relocate outer::legacy => outer :: acme\nenumerate\n",
            true,
        );
        assert_code(&v, 0, "wd1-ok-declared must verify");
        assert!(f.is_empty(), "{f:?}");
    }

    // Variant 1: destination populated in a second owned header (+ empty second owned header + negative control).
    {
        let fx = Fixture::new("wp223-v1-hdr");
        fx.write("pre/acme.h", "#pragma once\nnamespace acme { inline int d() { return 3; } }\n");
        fx.write(
            "pre/a.cpp",
            "#include \"acme.h\"\nnamespace legacy { inline int f() { return 1; } }\nint u() { return legacy::f() + acme::d(); }\n",
        );
        fx.write("post/acme.h", "#pragma once\nnamespace acme { inline int d() { return 3; } }\n");
        fx.write(
            "post/a.cpp",
            "#include \"acme.h\"\nnamespace acme { inline int f() { return 1; } }\nint u() { return acme::f() + acme::d(); }\n",
        );
        fx.write(
            "post-bad/acme.h",
            "#pragma once\nnamespace acme { inline int d() { return 4; } }\n",
        );
        fx.write(
            "post-bad/a.cpp",
            "#include \"acme.h\"\nnamespace acme { inline int f() { return 1; } }\nint u() { return acme::f() + acme::d(); }\n",
        );
        let pre = fx.path("pre");
        let post = fx.path("post");
        let post_bad = fx.path("post-bad");
        assert_clang19_valid(&pre, "a.cpp", &["-I."]);
        assert_clang19_valid(&post, "a.cpp", &["-I."]);
        assert_clang19_valid(&post_bad, "a.cpp", &["-I."]);
        let db = fx.db("cdb.json", &[("pre/a.cpp", "clang++ -std=c++20 -Ipre -c pre/a.cpp")]);
        let (v, _, f) = wp223_run(
            &fx,
            "v1-ok",
            &db,
            &pre,
            &post,
            None,
            "relocate legacy => :: acme\nenumerate\n",
            true,
        );
        assert_code(&v, 0, "V1 populated second owned header must verify");
        assert!(f.is_empty(), "{f:?}");
        let (vb, _, fb) = wp223_run(
            &fx,
            "v1-bad",
            &db,
            &pre,
            &post_bad,
            None,
            "relocate legacy => :: acme\nenumerate\n",
            true,
        );
        assert_code(&vb, 1, "V1 negative control must mismatch");
        assert_eq!(fb, vec![("changed".to_owned(), "acme::d()".to_owned())]);

        // V1b: empty destination in second owned header, included by a.cpp and not by c.cpp.
        let fx_e = Fixture::new("wp223-v1-empty-hdr");
        fx_e.write("pre/empty_acme.h", "#pragma once\nnamespace acme {}\n");
        fx_e.write(
            "pre/a.cpp",
            "#include \"empty_acme.h\"\nnamespace legacy { inline int f() { return 1; } }\n",
        );
        fx_e.write("pre/c.cpp", "namespace legacy { inline int h() { return 2; } }\n");
        fx_e.write("post/empty_acme.h", "#pragma once\nnamespace acme {}\n");
        fx_e.write(
            "post/a.cpp",
            "#include \"empty_acme.h\"\nnamespace acme { inline int f() { return 1; } }\n",
        );
        fx_e.write("post/c.cpp", "namespace acme { inline int h() { return 2; } }\n");
        let pre_e = fx_e.path("pre");
        let post_e = fx_e.path("post");
        for f in ["a.cpp", "c.cpp"] {
            assert_clang19_valid(&pre_e, f, &["-I."]);
            assert_clang19_valid(&post_e, f, &["-I."]);
        }
        let db_e = fx_e.db(
            "cdb.json",
            &[
                ("pre/a.cpp", "clang++ -std=c++20 -Ipre -c pre/a.cpp"),
                ("pre/c.cpp", "clang++ -std=c++20 -Ipre -c pre/c.cpp"),
            ],
        );
        let (ve, decl_e_bytes, fe) = wp223_run(
            &fx_e,
            "v1e",
            &db_e,
            &pre_e,
            &post_e,
            None,
            "relocate legacy => :: acme\nenumerate\n",
            true,
        );
        assert_code(&ve, 0, "V1b empty dest in second owned header must verify");
        assert!(fe.is_empty(), "{fe:?}");
        assert_eq!(&decl_e_bytes[12..16], &6u32.to_le_bytes());
    }

    // Variant 2: nested destinations (`legacy => acme::v2` where `acme` exists, and where `acme::v2` exists).
    {
        // V2a: `acme` exists populated, `acme::v2` is new.
        let fx = Fixture::new("wp223-v2a");
        fx.write(
            "pre/a.cpp",
            "namespace acme { inline int d() { return 3; } }\nnamespace legacy { inline int f() { return 1; } }\nint u() { return legacy::f() + acme::d(); }\n",
        );
        fx.write(
            "post/a.cpp",
            "namespace acme { inline int d() { return 3; } }\nnamespace acme::v2 { inline int f() { return 1; } }\nint u() { return acme::v2::f() + acme::d(); }\n",
        );
        let pre = fx.path("pre");
        let post = fx.path("post");
        assert_clang19_valid(&pre, "a.cpp", &[]);
        assert_clang19_valid(&post, "a.cpp", &[]);
        let db = fx.db("cdb.json", &[("pre/a.cpp", "clang++ -std=c++20 -c pre/a.cpp")]);
        let (v, _, f) = wp223_run(
            &fx,
            "v2a",
            &db,
            &pre,
            &post,
            None,
            "relocate legacy => acme :: v2\nenumerate\n",
            true,
        );
        assert_code(&v, 0, "V2a nested dest where acme exists must verify");
        assert!(f.is_empty(), "{f:?}");

        // V2b: `acme::v2` already exists populated (+ negative control).
        let fx2 = Fixture::new("wp223-v2b");
        fx2.write(
            "pre/a.cpp",
            "namespace acme::v2 { inline int d() { return 3; } }\nnamespace legacy { inline int f() { return 1; } }\nint u() { return legacy::f() + acme::v2::d(); }\n",
        );
        fx2.write(
            "post/a.cpp",
            "namespace acme::v2 { inline int d() { return 3; } }\nnamespace acme::v2 { inline int f() { return 1; } }\nint u() { return acme::v2::f() + acme::v2::d(); }\n",
        );
        fx2.write(
            "post-bad/a.cpp",
            "namespace acme::v2 { inline int d() { return 4; } }\nnamespace acme::v2 { inline int f() { return 1; } }\nint u() { return acme::v2::f() + acme::v2::d(); }\n",
        );
        let pre2 = fx2.path("pre");
        let post2 = fx2.path("post");
        let post2_bad = fx2.path("post-bad");
        assert_clang19_valid(&pre2, "a.cpp", &[]);
        assert_clang19_valid(&post2, "a.cpp", &[]);
        assert_clang19_valid(&post2_bad, "a.cpp", &[]);
        let db2 = fx2.db("cdb.json", &[("pre/a.cpp", "clang++ -std=c++20 -c pre/a.cpp")]);
        let (v2, _, f2) = wp223_run(
            &fx2,
            "v2b-ok",
            &db2,
            &pre2,
            &post2,
            None,
            "relocate legacy => acme :: v2\nenumerate\n",
            true,
        );
        assert_code(&v2, 0, "V2b nested dest where acme::v2 exists must verify");
        assert!(f2.is_empty(), "{f2:?}");
        let (v2b, _, f2b) = wp223_run(
            &fx2,
            "v2b-bad",
            &db2,
            &pre2,
            &post2_bad,
            None,
            "relocate legacy => acme :: v2\nenumerate\n",
            true,
        );
        assert_code(&v2b, 1, "V2b negative control must mismatch");
        assert_eq!(f2b, vec![("changed".to_owned(), "acme::v2::d()".to_owned())]);
    }

    // Variant 3: inline namespace in the destination.
    {
        // V3a: `namespace acme { inline namespace v1 { inline int d() { return 3; } } }`
        //      beside moved `legacy` (+ negative control).
        let fx = Fixture::new("wp223-v3a");
        fx.write(
            "pre/a.cpp",
            "namespace acme { inline namespace v1 { inline int d() { return 3; } } }\nnamespace legacy { inline int f() { return 1; } }\nint u() { return legacy::f() + acme::d(); }\n",
        );
        fx.write(
            "post/a.cpp",
            "namespace acme { inline namespace v1 { inline int d() { return 3; } } }\nnamespace acme { inline int f() { return 1; } }\nint u() { return acme::f() + acme::d(); }\n",
        );
        fx.write(
            "post-bad/a.cpp",
            "namespace acme { inline namespace v1 { inline int d() { return 4; } } }\nnamespace acme { inline int f() { return 1; } }\nint u() { return acme::f() + acme::d(); }\n",
        );
        let pre = fx.path("pre");
        let post = fx.path("post");
        let post_bad = fx.path("post-bad");
        assert_clang19_valid(&pre, "a.cpp", &[]);
        assert_clang19_valid(&post, "a.cpp", &[]);
        assert_clang19_valid(&post_bad, "a.cpp", &[]);
        let db = fx.db("cdb.json", &[("pre/a.cpp", "clang++ -std=c++20 -c pre/a.cpp")]);
        let (v, _, f) = wp223_run(
            &fx,
            "v3a-ok",
            &db,
            &pre,
            &post,
            None,
            "relocate legacy => :: acme\nenumerate\n",
            true,
        );
        assert_code(&v, 0, "V3a inline namespace inside dest must verify");
        assert!(f.is_empty(), "{f:?}");
        let (vb, _, fb) = wp223_run(
            &fx,
            "v3a-bad",
            &db,
            &pre,
            &post_bad,
            None,
            "relocate legacy => :: acme\nenumerate\n",
            true,
        );
        assert_code(&vb, 1, "V3a negative control must mismatch");
        assert_eq!(fb, vec![("changed".to_owned(), "acme::v1::d()".to_owned())]);

        // V3b: empty `inline namespace acme {}` with `inline namespace legacy { ... }` -> verified (DECL v6).
        let fx_i = Fixture::new("wp223-v3b");
        fx_i.write(
            "pre/a.cpp",
            "inline namespace acme {}\ninline namespace legacy { inline int f() { return 1; } }\n",
        );
        fx_i.write(
            "post/a.cpp",
            "inline namespace acme {}\ninline namespace acme { inline int f() { return 1; } }\n",
        );
        let pre_i = fx_i.path("pre");
        let post_i = fx_i.path("post");
        assert_clang19_valid(&pre_i, "a.cpp", &[]);
        assert_clang19_valid(&post_i, "a.cpp", &[]);
        let db_i = fx_i.db("cdb.json", &[("pre/a.cpp", "clang++ -std=c++20 -c pre/a.cpp")]);
        let (vi, decl_i_bytes, fi) = wp223_run(
            &fx_i,
            "v3b",
            &db_i,
            &pre_i,
            &post_i,
            None,
            "relocate legacy => :: acme\nenumerate\n",
            true,
        );
        assert_code(&vi, 0, "V3b empty inline namespace dest must verify");
        assert!(fi.is_empty(), "{fi:?}");
        assert_eq!(&decl_i_bytes[12..16], &6u32.to_le_bytes());

        // V3c: soundness control — plain `legacy` renamed into `inline namespace acme`
        //      changes `legacy`'s inline bit (WP-140 single-digest rule -> mismatch!).
        let fx_m = Fixture::new("wp223-v3c");
        fx_m.write("pre/a.cpp", "inline namespace acme { inline int d() { return 3; } }\nnamespace legacy { inline int f() { return 1; } }\n");
        fx_m.write("post/a.cpp", "inline namespace acme { inline int d() { return 3; } }\nnamespace acme { inline int f() { return 1; } }\n");
        let pre_m = fx_m.path("pre");
        let post_m = fx_m.path("post");
        assert_clang19_valid(&pre_m, "a.cpp", &[]);
        assert_clang19_valid(&post_m, "a.cpp", &[]);
        let db_m = fx_m.db("cdb.json", &[("pre/a.cpp", "clang++ -std=c++20 -c pre/a.cpp")]);
        let (vm, _, fm) = wp223_run(
            &fx_m,
            "v3c",
            &db_m,
            &pre_m,
            &post_m,
            None,
            "relocate legacy => :: acme\nenumerate\n",
            true,
        );
        assert_code(&vm, 1, "V3c plain legacy into inline acme must mismatch (WP-140)");
        assert!(fm.iter().any(|(k, n)| k == "changed" && n.starts_with("legacy")), "{fm:?}");
    }

    // Variant 4: destination exists in owned code AND in a dependency file at once (+ negative control).
    {
        let fx = Fixture::new("wp223-v4");
        fx.write(
            "pre/dep/acme.h",
            "#pragma once\nnamespace acme { inline int dep_d() { return 10; } }\n",
        );
        fx.write(
            "pre/a.cpp",
            "#include \"dep/acme.h\"\nnamespace acme { inline int own_d() { return 3; } }\nnamespace legacy { inline int f() { return 1; } }\nint u() { return legacy::f() + acme::own_d() + acme::dep_d(); }\n",
        );
        fx.write(
            "post/dep/acme.h",
            "#pragma once\nnamespace acme { inline int dep_d() { return 10; } }\n",
        );
        fx.write(
            "post/a.cpp",
            "#include \"dep/acme.h\"\nnamespace acme { inline int own_d() { return 3; } }\nnamespace acme { inline int f() { return 1; } }\nint u() { return acme::f() + acme::own_d() + acme::dep_d(); }\n",
        );
        fx.write(
            "post-bad/dep/acme.h",
            "#pragma once\nnamespace acme { inline int dep_d() { return 10; } }\n",
        );
        fx.write(
            "post-bad/a.cpp",
            "#include \"dep/acme.h\"\nnamespace acme { inline int own_d() { return 4; } }\nnamespace acme { inline int f() { return 1; } }\nint u() { return acme::f() + acme::own_d() + acme::dep_d(); }\n",
        );
        let pre = fx.path("pre");
        let post = fx.path("post");
        let post_bad = fx.path("post-bad");
        let dep = pre.join("dep");
        assert_clang19_valid(&pre, "a.cpp", &["-I."]);
        assert_clang19_valid(&post, "a.cpp", &["-I."]);
        assert_clang19_valid(&post_bad, "a.cpp", &["-I."]);
        let db = fx.db("cdb.json", &[("pre/a.cpp", "clang++ -std=c++20 -Ipre -c pre/a.cpp")]);
        let (v, _, f) = wp223_run(
            &fx,
            "v4-ok",
            &db,
            &pre,
            &post,
            Some(&dep),
            "relocate legacy => :: acme\nenumerate\n",
            true,
        );
        assert_code(&v, 0, "V4 owned + dependency dest must verify");
        assert!(f.is_empty(), "{f:?}");
        let (vb, _, fb) = wp223_run(
            &fx,
            "v4-bad",
            &db,
            &pre,
            &post_bad,
            Some(&dep),
            "relocate legacy => :: acme\nenumerate\n",
            true,
        );
        assert_code(&vb, 1, "V4 negative control must mismatch");
        assert_eq!(fb, vec![("changed".to_owned(), "acme::own_d()".to_owned())]);
    }
}

/// WP-223 FR1 WA1 repro (kills per-file post-only matching):
/// `f.h` has `#ifdef X namespace acme {} #endif` + `namespace legacy { inline int f() { return 1; } }`.
/// Observer `a.cpp` (`-DX`) has the pre-image opening of `acme` in `f.h`; observer `b.cpp` (no `-DX`)
/// does NOT. With `enumerate`, BOTH observers must verify (`b.cpp` does NOT emit `added acme`).
/// Includes negative controls where `f()` changes and where `acme` becomes `inline`.
#[test]
#[allow(clippy::too_many_lines, reason = "WA1 repro + 2 negative soundness controls")]
fn wp223_conditional_opening_other_observer() {
    let fx = Fixture::new("wp223-wa1-repro");
    let pre_h = "#pragma once\n#ifdef X\nnamespace acme {}\n#endif\nnamespace legacy { inline int f() { return 1; } }\n";
    let post_h = "#pragma once\n#ifdef X\nnamespace acme {}\n#endif\nnamespace acme { inline int f() { return 1; } }\n";
    let post_bad_f = "#pragma once\n#ifdef X\nnamespace acme {}\n#endif\nnamespace acme { inline int f() { return 2; } }\n";
    let post_bad_inline = "#pragma once\n#ifdef X\ninline namespace acme {}\n#endif\nnamespace acme { inline int f() { return 1; } }\n";
    let pre_tu = "#include \"f.h\"\nint u() { return legacy::f(); }\n";
    let post_tu = "#include \"f.h\"\nint u() { return acme::f(); }\n";

    fx.write("pre/f.h", pre_h);
    fx.write("pre/a.cpp", pre_tu);
    fx.write("pre/b.cpp", pre_tu);
    for (dir, h) in
        [("post", post_h), ("post-bad-f", post_bad_f), ("post-bad-inl", post_bad_inline)]
    {
        fx.write(&format!("{dir}/f.h"), h);
        fx.write(&format!("{dir}/a.cpp"), post_tu);
        fx.write(&format!("{dir}/b.cpp"), post_tu);
    }

    let pre = fx.path("pre");
    let post = fx.path("post");
    let post_edited_f = fx.path("post-bad-f");
    let post_inline = fx.path("post-bad-inl");
    for dir in [&pre, &post, &post_edited_f, &post_inline] {
        assert_clang19_valid(dir, "a.cpp", &["-I.", "-DX"]);
        assert_clang19_valid(dir, "b.cpp", &["-I."]);
    }

    let db = fx.db(
        "cdb.json",
        &[
            ("pre/a.cpp", "clang++ -std=c++20 -Ipre -DX -c pre/a.cpp"),
            ("pre/b.cpp", "clang++ -std=c++20 -Ipre -c pre/b.cpp"),
        ],
    );
    let (v_ok, decl_bytes, findings) = wp223_run(
        &fx,
        "wa1-ok",
        &db,
        &pre,
        &post,
        None,
        "relocate legacy => :: acme\nenumerate\n",
        true,
    );
    assert_code(&v_ok, 0, "WA1: both a.cpp (-DX) and b.cpp (no -DX) must verify");
    assert!(findings.is_empty(), "{findings:?}");
    let decl = Declared::from_bytes(&decl_bytes).unwrap();
    assert_eq!(decl.existing_openings().len(), 1);
    assert_eq!(decl.existing_openings()[0].file, pre.join("f.h").to_str().unwrap().as_bytes());

    // Negative control 1: moved `f()` body changes -> mismatch naming `legacy::f()`.
    let (v_edited_f, _, findings_edited_f) = wp223_run(
        &fx,
        "wa1-bad-f",
        &db,
        &pre,
        &post_edited_f,
        None,
        "relocate legacy => :: acme\nenumerate\n",
        true,
    );
    assert_code(&v_edited_f, 1, "WA1 negative control: changed f() must mismatch");
    assert_eq!(findings_edited_f, vec![("changed".to_owned(), "legacy::f()".to_owned())]);

    // Negative control 2: `namespace acme {}` becomes `inline namespace acme {}` -> mismatch in a.cpp.
    let (v_inline, _, findings_inline) = wp223_run(
        &fx,
        "wa1-bad-inl",
        &db,
        &pre,
        &post_inline,
        None,
        "relocate legacy => :: acme\nenumerate\n",
        true,
    );
    assert_code(&v_inline, 1, "WA1 negative control: inline change on acme must mismatch");
    assert!(
        findings_inline.iter().any(|(k, n)| k == "changed" && n == "acme"),
        "{findings_inline:?}"
    );
}

/// WP-223 FR1 WA1: all 4 required variants of conditional / per-observer openings,
/// each checked with `clang++-19 -std=c++20 -fsyntax-only` on pre & post:
/// 1. macro-conditional opening (`#if MODE == 1`);
/// 2. `#if __has_include(...)`;
/// 3. opening in a header included under different macros in two observers;
/// 4. two observers with different include orders.
#[test]
#[allow(clippy::too_many_lines, reason = "all 4 mandatory WA1 variants with clang-19 checks")]
fn wp223_wa1_four_variants_conditional_openings() {
    // WA1 Variant 1: `#if MODE == 1` macro-conditional opening.
    {
        let fx = Fixture::new("wp223-wa1-v1-macro");
        let pre_h = "#pragma once\n#if MODE == 1\nnamespace acme {}\n#endif\nnamespace legacy { inline int f() { return 1; } }\n";
        let post_h = "#pragma once\n#if MODE == 1\nnamespace acme {}\n#endif\nnamespace acme { inline int f() { return 1; } }\n";
        let pre_tu = "#include \"f.h\"\nint u() { return legacy::f(); }\n";
        let post_tu = "#include \"f.h\"\nint u() { return acme::f(); }\n";
        fx.write("pre/f.h", pre_h);
        fx.write("pre/a.cpp", pre_tu);
        fx.write("pre/b.cpp", pre_tu);
        fx.write("post/f.h", post_h);
        fx.write("post/a.cpp", post_tu);
        fx.write("post/b.cpp", post_tu);
        let pre = fx.path("pre");
        let post = fx.path("post");
        for dir in [&pre, &post] {
            assert_clang19_valid(dir, "a.cpp", &["-I.", "-DMODE=1"]);
            assert_clang19_valid(dir, "b.cpp", &["-I.", "-DMODE=0"]);
        }
        let db = fx.db(
            "cdb.json",
            &[
                ("pre/a.cpp", "clang++ -std=c++20 -Ipre -DMODE=1 -c pre/a.cpp"),
                ("pre/b.cpp", "clang++ -std=c++20 -Ipre -DMODE=0 -c pre/b.cpp"),
            ],
        );
        let (v, _, f) = wp223_run(
            &fx,
            "wa1-v1",
            &db,
            &pre,
            &post,
            None,
            "relocate legacy => :: acme\nenumerate\n",
            true,
        );
        assert_code(&v, 0, "WA1 V1 (#if MODE == 1) must verify");
        assert!(f.is_empty(), "{f:?}");
    }

    // WA1 Variant 2: `#if __has_include("flag.h")`.
    {
        let fx = Fixture::new("wp223-wa1-v2-hasinc");
        let pre_h = "#pragma once\n#if __has_include(\"flag.h\")\nnamespace acme {}\n#endif\nnamespace legacy { inline int f() { return 1; } }\n";
        let post_h = "#pragma once\n#if __has_include(\"flag.h\")\nnamespace acme {}\n#endif\nnamespace acme { inline int f() { return 1; } }\n";
        let pre_tu = "#include \"f.h\"\nint u() { return legacy::f(); }\n";
        let post_tu = "#include \"f.h\"\nint u() { return acme::f(); }\n";
        fx.write("pre/inc_a/flag.h", "#pragma once\n");
        fx.write("pre/f.h", pre_h);
        fx.write("pre/a.cpp", pre_tu);
        fx.write("pre/b.cpp", pre_tu);
        fx.write("post/inc_a/flag.h", "#pragma once\n");
        fx.write("post/f.h", post_h);
        fx.write("post/a.cpp", post_tu);
        fx.write("post/b.cpp", post_tu);
        let pre = fx.path("pre");
        let post = fx.path("post");
        for dir in [&pre, &post] {
            assert_clang19_valid(dir, "a.cpp", &["-I.", "-Iinc_a"]);
            assert_clang19_valid(dir, "b.cpp", &["-I."]);
        }
        let db = fx.db(
            "cdb.json",
            &[
                ("pre/a.cpp", "clang++ -std=c++20 -Ipre -Ipre/inc_a -c pre/a.cpp"),
                ("pre/b.cpp", "clang++ -std=c++20 -Ipre -c pre/b.cpp"),
            ],
        );
        let (v, _, f) = wp223_run(
            &fx,
            "wa1-v2",
            &db,
            &pre,
            &post,
            None,
            "relocate legacy => :: acme\nenumerate\n",
            true,
        );
        assert_code(&v, 0, "WA1 V2 (__has_include) must verify");
        assert!(f.is_empty(), "{f:?}");
    }

    // WA1 Variant 3: header included under different macros defined in the two TUs.
    {
        let fx = Fixture::new("wp223-wa1-v3-tu-macros");
        let pre_h = "#pragma once\n#if ENABLE_ACME\nnamespace acme {}\n#endif\nnamespace legacy { inline int f() { return 1; } }\n";
        let post_h = "#pragma once\n#if ENABLE_ACME\nnamespace acme {}\n#endif\nnamespace acme { inline int f() { return 1; } }\n";
        let pre_a = "#define ENABLE_ACME 1\n#include \"f.h\"\nint ua() { return legacy::f(); }\n";
        let post_a = "#define ENABLE_ACME 1\n#include \"f.h\"\nint ua() { return acme::f(); }\n";
        let pre_b = "#define ENABLE_ACME 0\n#include \"f.h\"\nint ub() { return legacy::f(); }\n";
        let post_b = "#define ENABLE_ACME 0\n#include \"f.h\"\nint ub() { return acme::f(); }\n";
        fx.write("pre/f.h", pre_h);
        fx.write("pre/a.cpp", pre_a);
        fx.write("pre/b.cpp", pre_b);
        fx.write("post/f.h", post_h);
        fx.write("post/a.cpp", post_a);
        fx.write("post/b.cpp", post_b);
        let pre = fx.path("pre");
        let post = fx.path("post");
        for dir in [&pre, &post] {
            assert_clang19_valid(dir, "a.cpp", &["-I."]);
            assert_clang19_valid(dir, "b.cpp", &["-I."]);
        }
        let db = fx.db(
            "cdb.json",
            &[
                ("pre/a.cpp", "clang++ -std=c++20 -Ipre -c pre/a.cpp"),
                ("pre/b.cpp", "clang++ -std=c++20 -Ipre -c pre/b.cpp"),
            ],
        );
        let (v, _, f) = wp223_run(
            &fx,
            "wa1-v3",
            &db,
            &pre,
            &post,
            None,
            "relocate legacy => :: acme\nenumerate\n",
            true,
        );
        assert_code(&v, 0, "WA1 V3 (header under different TU macros) must verify");
        assert!(f.is_empty(), "{f:?}");
    }

    // WA1 Variant 4: two observers with different include orders (`defs.h` before/after `f.h`).
    {
        let fx = Fixture::new("wp223-wa1-v4-inc-order");
        let defs = "#pragma once\n#define HAVE_ACME 1\n";
        let pre_h = "#pragma once\n#ifdef HAVE_ACME\nnamespace acme {}\n#endif\nnamespace legacy { inline int f() { return 1; } }\n";
        let post_h = "#pragma once\n#ifdef HAVE_ACME\nnamespace acme {}\n#endif\nnamespace acme { inline int f() { return 1; } }\n";
        let pre_a = "#include \"defs.h\"\n#include \"f.h\"\nint ua() { return legacy::f(); }\n";
        let post_a = "#include \"defs.h\"\n#include \"f.h\"\nint ua() { return acme::f(); }\n";
        let pre_b = "#include \"f.h\"\n#include \"defs.h\"\nint ub() { return legacy::f(); }\n";
        let post_b = "#include \"f.h\"\n#include \"defs.h\"\nint ub() { return acme::f(); }\n";
        fx.write("pre/defs.h", defs);
        fx.write("pre/f.h", pre_h);
        fx.write("pre/a.cpp", pre_a);
        fx.write("pre/b.cpp", pre_b);
        fx.write("post/defs.h", defs);
        fx.write("post/f.h", post_h);
        fx.write("post/a.cpp", post_a);
        fx.write("post/b.cpp", post_b);
        let pre = fx.path("pre");
        let post = fx.path("post");
        for dir in [&pre, &post] {
            assert_clang19_valid(dir, "a.cpp", &["-I."]);
            assert_clang19_valid(dir, "b.cpp", &["-I."]);
        }
        let db = fx.db(
            "cdb.json",
            &[
                ("pre/a.cpp", "clang++ -std=c++20 -Ipre -c pre/a.cpp"),
                ("pre/b.cpp", "clang++ -std=c++20 -Ipre -c pre/b.cpp"),
            ],
        );
        let (v, _, f) = wp223_run(
            &fx,
            "wa1-v4",
            &db,
            &pre,
            &post,
            None,
            "relocate legacy => :: acme\nenumerate\n",
            true,
        );
        assert_code(&v, 0, "WA1 V4 (different include orders) must verify");
        assert!(f.is_empty(), "{f:?}");
    }
}

/// WP-223 FR1 SF2 (lands reviewer probes `zz_vi_vii_hand_and_stale` + no-`--owned` check):
/// any hand-built `DECL` v6 `existing_openings` value is sound (inert or fail-closed):
/// - entries for unrelated `other`, rule source `legacy`, and stale `acme` (not opened in
///   pre-image) are inert on a valid migration and remain fail-closed when post has a real error;
/// - against a map shard without `--owned` (no section 43), `existing_openings` is ignored
///   (fail-closed when pre has `namespace acme {}`).
#[test]
#[allow(
    clippy::too_many_lines,
    reason = "tests hand-built other/legacy/stale entries + no-owned shard"
)]
fn wp223_hand_built_entries_sound_inert_or_fail_closed() {
    use slip_model::declared::ExistingOpening;

    let ns_key = |name: &[u8]| -> Digest {
        Key {
            kind: KeyKind::Namespace,
            parent: Parent::Root,
            name: Name::Identifier(name.to_vec()),
            disc: None,
        }
        .id()
    };

    // Part 1: hand-built entries for `other`, `legacy`, and stale `acme` on a valid post-image
    // (inert -> verified) and on a post-image with an edited body (fail-closed -> mismatch).
    {
        let fx = Fixture::new("wp223-sf2-hand");
        let pre_a = "namespace other {}\nnamespace legacy { inline int f() { return 1; } }\nnamespace other { inline int g() { return legacy::f(); } }\n";
        let post_ok = "namespace other {}\nnamespace acme { inline int f() { return 1; } }\nnamespace other { inline int g() { return acme::f(); } }\n";
        let post_bad = "namespace other {}\nnamespace legacy {}\nnamespace acme { inline int f() { return 2; } }\nnamespace other { inline int g() { return acme::f(); } }\n";
        fx.write("pre/a.cpp", pre_a);
        fx.write("post/a.cpp", post_ok);
        fx.write("post-bad/a.cpp", post_bad);
        let pre = fx.path("pre");
        let post = fx.path("post");
        let post_b = fx.path("post-bad");
        let db = fx.db("cdb.json", &[("pre/a.cpp", "clang++ -std=c++20 -c pre/a.cpp")]);
        let store = fx.path("store");
        let parsed = fx.slip(&["parse", "--db", s(&db), "--store", s(&store), "--owned", s(&pre)]);
        assert_code(&parsed, 0, "sf2 parse");
        let plan_id = parse_hex_line(&parsed.stdout, "plan ");

        let txt = fx.write("d.txt", "relocate legacy => :: acme\n");
        let base_path = fx.path("base.decl");
        let d_base = fx.slip(&[
            "declare",
            "--plan",
            &plan_id.to_string(),
            "--from",
            s(&txt),
            "--out",
            s(&base_path),
            "--owned",
            s(&pre),
            "--root",
            s(&pre),
            "--post",
            s(&post),
            "--store",
            s(&store),
        ]);
        assert_code(&d_base, 0, "sf2 declare");
        let base_decl = Declared::from_bytes(&std::fs::read(&base_path).unwrap()).unwrap();
        let file = pre.join("a.cpp").to_str().unwrap().as_bytes().to_vec();

        for (i, label_key) in
            [("other", b"other".as_slice()), ("legacy", b"legacy"), ("acme", b"acme")]
                .into_iter()
                .enumerate()
        {
            let (label, name_bytes) = label_key;
            let hand = base_decl
                .clone()
                .with_existing_openings(vec![ExistingOpening {
                    key: ns_key(name_bytes),
                    file: file.clone(),
                }])
                .unwrap();
            let p = fx.path(&format!("hand-{label}.decl"));
            std::fs::write(&p, hand.to_bytes()).unwrap();
            let round_ok = (i as u64) * 2 + 1;
            let v_ok = fx.slip(&[
                "verify",
                "--plan",
                &plan_id.to_string(),
                "--declared",
                s(&p),
                "--root",
                s(&pre),
                "--post",
                s(&post),
                "--store",
                s(&store),
                "--round",
                &round_ok.to_string(),
            ]);
            assert_code(&v_ok, 0, &format!("hand-built {label} entry must be inert on valid post"));
            let round_bad = round_ok + 1;
            let v_bad = fx.slip(&[
                "verify",
                "--plan",
                &plan_id.to_string(),
                "--declared",
                s(&p),
                "--root",
                s(&pre),
                "--post",
                s(&post_b),
                "--store",
                s(&store),
                "--round",
                &round_bad.to_string(),
            ]);
            assert_code(
                &v_bad,
                1,
                &format!("hand-built {label} entry must still fail closed on edited post"),
            );
        }
    }

    // Part 2: map shard parsed WITHOUT `--owned` -> hand-built `(acme, a.cpp)` is ignored
    // (fails closed when pre has `namespace acme {}`).
    {
        let fx = Fixture::new("wp223-sf2-no-owned");
        fx.write(
            "pre/a.cpp",
            "namespace acme {}\nnamespace legacy { inline int f() { return 1; } }\n",
        );
        fx.write(
            "post/a.cpp",
            "namespace acme {}\nnamespace acme { inline int f() { return 1; } }\n",
        );
        let pre = fx.path("pre");
        let post = fx.path("post");
        let db = fx.db("cdb.json", &[("pre/a.cpp", "clang++ -std=c++20 -c pre/a.cpp")]);
        let store = fx.path("store");
        // Parse WITHOUT `--owned` (no section 43 owned_lists in map shard).
        let parsed = fx.slip(&["parse", "--db", s(&db), "--store", s(&store)]);
        assert_code(&parsed, 0, "no-owned parse");
        let plan_id = parse_hex_line(&parsed.stdout, "plan ");

        let txt = fx.write("d.txt", "relocate legacy => :: acme\n");
        let base_path = fx.path("base.decl");
        let d_base = fx.slip(&[
            "declare",
            "--plan",
            &plan_id.to_string(),
            "--from",
            s(&txt),
            "--out",
            s(&base_path),
            "--owned",
            s(&pre),
            "--root",
            s(&pre),
            "--post",
            s(&post),
            "--store",
            s(&store),
        ]);
        assert_code(&d_base, 0, "no-owned declare");
        let base_decl = Declared::from_bytes(&std::fs::read(&base_path).unwrap()).unwrap();
        let hand = base_decl
            .with_existing_openings(vec![ExistingOpening {
                key: ns_key(b"acme"),
                file: pre.join("a.cpp").to_str().unwrap().as_bytes().to_vec(),
            }])
            .unwrap();
        let p = fx.path("hand.decl");
        std::fs::write(&p, hand.to_bytes()).unwrap();
        let v = fx.slip(&[
            "verify",
            "--plan",
            &plan_id.to_string(),
            "--declared",
            s(&p),
            "--root",
            s(&pre),
            "--post",
            s(&post),
            "--store",
            s(&store),
        ]);
        assert_code(
            &v,
            1,
            "without pre-image owned_lists, hand-built existing_openings must fail closed",
        );
    }
}

/// WP-223 FR1: permanent non-`zz` versions of reviewer probes from `review-probes/wp223`:
/// - (v) moved entity landing in an empty inline namespace of the destination (`acme::v1::f`) fails closed;
/// - (i) moved block written into shared header `acme.h` changing `b.cpp`'s `f(0)` callee fails closed;
/// - (iii) opening populated in `a.cpp` (`-DX`) and empty in `b.cpp` verifies both observers;
/// - (iv) macro-created opening (`OPEN_ACME CLOSE`) verifies cleanly.
#[test]
#[allow(clippy::too_many_lines, reason = "4 reviewer probes from review-probes/wp223")]
fn wp223_review_probes_inline_shared_header_macro_and_cond_pop() {
    // (v) Inline namespace landing: good verifies; moving `f` into `acme::v1` mismatches.
    {
        let fx = Fixture::new("wp223-probe-inline");
        let pre = "namespace acme { inline namespace v1 {} }\nnamespace legacy { int f() { return 1; } }\nint u() { return legacy::f(); }\n";
        let good = "namespace acme { inline namespace v1 {} }\nnamespace acme { int f() { return 1; } }\nint u() { return acme::f(); }\n";
        let bad = "namespace acme { inline namespace v1 { int f() { return 1; } } }\nint u() { return acme::f(); }\n";
        fx.write("pre/a.cpp", pre);
        fx.write("post/a.cpp", good);
        fx.write("post-bad/a.cpp", bad);
        let pre_p = fx.path("pre");
        let post_p = fx.path("post");
        let post_b = fx.path("post-bad");
        for dir in [&pre_p, &post_p, &post_b] {
            assert_clang19_valid(dir, "a.cpp", &[]);
        }
        let db = fx.db("cdb.json", &[("pre/a.cpp", "clang++ -std=c++20 -c pre/a.cpp")]);
        let (vg, _, fg) = wp223_run(
            &fx,
            "inl-good",
            &db,
            &pre_p,
            &post_p,
            None,
            "relocate legacy => :: acme\nenumerate\n",
            true,
        );
        assert_code(&vg, 0, "probe (v) good inline landing must verify");
        assert!(fg.is_empty(), "{fg:?}");
        let (vb, _, fb) = wp223_run(
            &fx,
            "inl-bad",
            &db,
            &pre_p,
            &post_b,
            None,
            "relocate legacy => :: acme\nenumerate\n",
            true,
        );
        assert_code(&vb, 1, "probe (v) f landing in acme::v1 must mismatch");
        assert!(!fb.is_empty());
    }

    // (i) Moved into shared header `acme.h`: `b.cpp`'s `f(0)` switches callee -> mismatch!
    {
        let fx = Fixture::new("wp223-probe-shared");
        fx.write("pre/acme.h", "#pragma once\nnamespace acme {}\n");
        fx.write(
            "post/acme.h",
            "#pragma once\nnamespace acme { inline int f(int) { return 1; } }\n",
        );
        fx.write(
            "pre/a.cpp",
            "#include \"acme.h\"\nnamespace legacy { inline int f(int) { return 1; } }\nint ua() { return legacy::f(0); }\n",
        );
        fx.write("post/a.cpp", "#include \"acme.h\"\nint ua() { return acme::f(0); }\n");
        let b = "#include \"acme.h\"\nusing namespace acme;\nint f(long) { return 7; }\nint ub() { return f(0); }\n";
        fx.write("pre/b.cpp", b);
        fx.write("post/b.cpp", b);
        let pre_p = fx.path("pre");
        let post_p = fx.path("post");
        let db = fx.db(
            "cdb.json",
            &[
                ("pre/a.cpp", "clang++ -std=c++20 -Ipre -c pre/a.cpp"),
                ("pre/b.cpp", "clang++ -std=c++20 -Ipre -c pre/b.cpp"),
            ],
        );
        let (v, _, f) = wp223_run(
            &fx,
            "shared",
            &db,
            &pre_p,
            &post_p,
            None,
            "relocate legacy => :: acme\nenumerate\n",
            true,
        );
        assert_code(&v, 1, "probe (i) changed callee ub() must mismatch");
        assert!(f.iter().any(|(k, n)| k == "changed" && n == "ub()"), "{f:?}");
    }

    // (iii) Opening populated in `a.cpp` (`-DX`) and empty in `b.cpp`: both verify!
    {
        let fx = Fixture::new("wp223-probe-cond-pop");
        let h =
            "#pragma once\nnamespace acme {\n#ifdef X\ninline int y() { return 5; }\n#endif\n}\n";
        fx.write("pre/acme.h", h);
        fx.write("post/acme.h", h);
        fx.write(
            "pre/a.cpp",
            "#include \"acme.h\"\nnamespace legacy { inline int f() { return 1; } }\n",
        );
        fx.write(
            "post/a.cpp",
            "#include \"acme.h\"\nnamespace acme { inline int f() { return 1; } }\n",
        );
        fx.write(
            "pre/b.cpp",
            "#include \"acme.h\"\nnamespace legacy { inline int g() { return 2; } }\n",
        );
        fx.write(
            "post/b.cpp",
            "#include \"acme.h\"\nnamespace acme { inline int g() { return 2; } }\n",
        );
        let pre_p = fx.path("pre");
        let post_p = fx.path("post");
        let db = fx.db(
            "cdb.json",
            &[
                ("pre/a.cpp", "clang++ -std=c++20 -Ipre -DX -c pre/a.cpp"),
                ("pre/b.cpp", "clang++ -std=c++20 -Ipre -c pre/b.cpp"),
            ],
        );
        let (v, _, f) = wp223_run(
            &fx,
            "cond-pop",
            &db,
            &pre_p,
            &post_p,
            None,
            "relocate legacy => :: acme\nenumerate\n",
            true,
        );
        assert_code(&v, 0, "probe (iii) populated in a.cpp, empty in b.cpp must verify");
        assert!(f.is_empty(), "{f:?}");
    }

    // (iv) Macro-created empty opening (`OPEN_ACME CLOSE`) verifies cleanly.
    {
        let fx = Fixture::new("wp223-probe-macro-open");
        let m = "#pragma once\n#define OPEN_ACME namespace acme {\n#define CLOSE }\n";
        fx.write("pre/m.h", m);
        fx.write("post/m.h", m);
        fx.write(
            "pre/a.cpp",
            "#include \"m.h\"\nOPEN_ACME CLOSE\nnamespace legacy { inline int f() { return 1; } }\n",
        );
        fx.write(
            "post/a.cpp",
            "#include \"m.h\"\nOPEN_ACME CLOSE\nnamespace acme { inline int f() { return 1; } }\n",
        );
        let pre_p = fx.path("pre");
        let post_p = fx.path("post");
        assert_clang19_valid(&pre_p, "a.cpp", &["-I."]);
        assert_clang19_valid(&post_p, "a.cpp", &["-I."]);
        let db = fx.db("cdb.json", &[("pre/a.cpp", "clang++ -std=c++20 -Ipre -c pre/a.cpp")]);
        let (v, _, f) = wp223_run(
            &fx,
            "macro-open",
            &db,
            &pre_p,
            &post_p,
            None,
            "relocate legacy => :: acme\nenumerate\n",
            true,
        );
        assert_code(&v, 0, "probe (iv) macro-created opening must verify");
        assert!(f.is_empty(), "{f:?}");
    }
}

/// WP-223 FR2 (re-check b MF1, review N1): the post-image itself must open
/// `n` in `F` for an active entry `(U(n), F)` to apply (`spec/verify.md`
/// §2.1). Bug class: a fail-closed check whose only tests reach it from one
/// side (the pre-image half of the `(n, F)` pairing was tested, the
/// post-image half was not; mutant M3, "any entry under `U(n)` applies
/// whatever the post file", survived every permanent test).
///
/// Shape (review probe V2): the empty opening `namespace acme {}` in `f.h`
/// is deleted and the moved block opens `acme` in `g.h`. The images are
/// equal programs (clang 19, `-std=c++20 -I.`, linked and run: the pre and
/// the post both return 1; `llvm-nm-19 --defined-only` shows
/// `_ZN6legacy1fEv` in the pre and `_ZN4acme1fEv` in the post, nothing
/// else under `_ZN`). Verify refuses it (`removed acme`): the entry is
/// `(acme, f.h)` and the post opens `acme` only in `g.h`. This is the
/// specified over-rejection (safe side), pinned so the post-file rule
/// cannot be dropped silently. The control keeps the opening in `f.h` and
/// verifies.
#[test]
fn wp223_post_must_open_n_in_f() {
    let fx = Fixture::new("wp223-fr2-mf1");
    let tu_pre = "#include \"f.h\"\n#include \"g.h\"\nint u() { return legacy::f(); }\nint main() { return u(); }\n";
    let tu_post = "#include \"f.h\"\n#include \"g.h\"\nint u() { return acme::f(); }\nint main() { return u(); }\n";
    fx.write("pre/f.h", "#pragma once\nnamespace acme {}\n");
    fx.write("pre/g.h", "#pragma once\nnamespace legacy { inline int f() { return 1; } }\n");
    fx.write("pre/a.cpp", tu_pre);
    // Moved: f.h loses the opening, g.h opens acme with the moved block.
    fx.write("post/f.h", "#pragma once\n");
    fx.write("post/g.h", "#pragma once\nnamespace acme { inline int f() { return 1; } }\n");
    fx.write("post/a.cpp", tu_post);
    // Control: f.h keeps its empty opening.
    fx.write("post-kept/f.h", "#pragma once\nnamespace acme {}\n");
    fx.write("post-kept/g.h", "#pragma once\nnamespace acme { inline int f() { return 1; } }\n");
    fx.write("post-kept/a.cpp", tu_post);
    let pre = fx.path("pre");
    let post = fx.path("post");
    let kept = fx.path("post-kept");
    for dir in [&pre, &post, &kept] {
        assert_clang19_valid(dir, "a.cpp", &["-I."]);
    }
    let db = fx.db("cdb.json", &[("pre/a.cpp", "clang++ -std=c++20 -Ipre -c pre/a.cpp")]);
    let en = "relocate legacy => :: acme\nenumerate\n";

    let (v, decl_bytes, findings) = wp223_run(&fx, "moved", &db, &pre, &post, None, en, true);
    let decl = Declared::from_bytes(&decl_bytes).unwrap();
    assert_eq!(decl.existing_openings().len(), 1, "enumerate records (acme, f.h)");
    assert_eq!(decl.existing_openings()[0].file, pre.join("f.h").to_str().unwrap().as_bytes());
    assert_code(&v, 1, "MF1: an opening moved to another file is the specified over-rejection");
    assert_eq!(findings, vec![("removed".to_owned(), "acme".to_owned())]);

    let (vk, _, fk) = wp223_run(&fx, "kept", &db, &pre, &kept, None, en, true);
    assert_code(&vk, 0, "MF1 control: the post keeps acme opened in f.h");
    assert!(fk.is_empty(), "{fk:?}");
}

/// Runs `parse --owned` -> `declare` (no `enumerate`) -> hand-built
/// `existing_openings` -> `tamper(store, plan id, plan)` -> `verify`, and
/// returns `(verify output, findings)` (WP-223 FR2).
fn wp223_tampered_run(
    fx: &Fixture,
    tag: &str,
    db: &Path,
    pre: &Path,
    post: &Path,
    hand: &[slip_model::declared::ExistingOpening],
    tamper: &dyn Fn(&Store, &Digest, &Plan),
) -> (Output, Vec<(String, String)>) {
    let store = fx.path(&format!("store-{tag}"));
    let parsed = fx.slip(&["parse", "--db", s(db), "--store", s(&store), "--owned", s(pre)]);
    assert_code(&parsed, 0, &format!("{tag}: parse"));
    let plan_id = parse_hex_line(&parsed.stdout, "plan ");
    let plan_s = plan_id.to_string();
    let txt = fx.write(&format!("decl-{tag}.txt"), "relocate legacy => :: acme\n");
    let decl_path = fx.path(&format!("{tag}.decl"));
    let declared = fx.slip(&[
        "declare",
        "--plan",
        &plan_s,
        "--from",
        s(&txt),
        "--out",
        s(&decl_path),
        "--owned",
        s(pre),
        "--root",
        s(pre),
        "--post",
        s(post),
        "--store",
        s(&store),
    ]);
    assert_code(&declared, 0, &format!("{tag}: declare"));
    let decl = Declared::from_bytes(&std::fs::read(&decl_path).unwrap()).unwrap();
    let decl = decl.with_existing_openings(hand.to_vec()).unwrap();
    std::fs::write(&decl_path, decl.to_bytes()).unwrap();
    {
        let st = Store::open(&store, Access::Shared).unwrap();
        let plan = read_plan(&st, &plan_id);
        tamper(&st, &plan_id, &plan);
    }
    let rep = fx.path(&format!("rep-{tag}.json"));
    let verified = fx.slip(&[
        "verify",
        "--plan",
        &plan_s,
        "--declared",
        s(&decl_path),
        "--root",
        s(pre),
        "--post",
        s(post),
        "--store",
        s(&store),
        "--findings",
        "100",
        "--locate",
        "100",
        "--report",
        s(&rep),
    ]);
    let findings = if std::fs::metadata(&rep).is_ok() { report_findings(&rep) } else { Vec::new() };
    (verified, findings)
}

/// The observer of `plan` whose main file's path ends with `file`.
fn wp223_observer<'p>(plan: &'p Plan, file: &str) -> &'p slip_model::Observer {
    plan.observers
        .iter()
        .find(|o| String::from_utf8_lossy(&o.main.path).ends_with(file))
        .unwrap_or_else(|| panic!("no observer for {file}"))
}

/// Rewrites `obs`'s round-0 map shard in `st` through `edit`.
fn wp223_edit_map_shard(
    st: &Store,
    plan_id: &Digest,
    obs: &slip_model::Observer,
    edit: &dyn Fn(&mut Shard),
) {
    let bytes = st.read_shard(plan_id, Phase::Map, 0, &obs.id).unwrap().unwrap();
    let mut shard = Shard::from_bytes(&bytes).unwrap();
    edit(&mut shard);
    st.publish_shard(plan_id, Phase::Map, 0, &obs.id, &shard.to_bytes()).unwrap();
}

/// `obs`'s round-0 map shard section 43 blob ids.
fn wp223_list_ids(st: &Store, plan_id: &Digest, obs: &slip_model::Observer) -> Vec<Digest> {
    let bytes = st.read_shard(plan_id, Phase::Map, 0, &obs.id).unwrap().unwrap();
    Shard::from_bytes(&bytes).unwrap().owned_lists.unwrap().lists
}

/// WP-223 FR2 (re-check b MF2; lands probe `zz_q3`): every fail-closed
/// check of `active_existing_openings` on the pre shard's section 43,
/// reached from the side that tampers with it. Bug class: a fail-closed
/// check whose only tests reach it from one side (only "no section 43" had
/// a permanent test; mutants A1, no `Ownership` digest check, and A2, no
/// incomplete-lists check, survived).
///
/// A hand-built entry `(acme, a.cpp)` makes `a.cpp` verify; the control
/// without it gives `removed acme`. The store is then rewritten after
/// `declare`, and each tamper must be inert (exit 1, `removed acme`) or a
/// job failure (exit 4), never `verified`:
/// - wrong `files` digest, each counter that marks the lists incomplete
///   (`map.owned.incomplete`, `map.owned.unkeyed`, `map.owned.cause.*`),
///   section 43 removed, its lists emptied, and `b.cpp`'s section 43
///   grafted into `a.cpp`'s shard (its digest matches): 1;
/// - a missing blob, a truncated blob (hash mismatch), an undecodable blob: 4.
#[test]
#[allow(clippy::too_many_lines, reason = "one fixture, ten tamper cases with their exit codes")]
fn wp223_tampered_section_43_inert_or_err() {
    use slip_model::declared::ExistingOpening;
    type Tamper = Box<dyn Fn(&Store, &Digest, &Plan)>;

    let fx = Fixture::new("wp223-fr2-mf2");
    fx.write(
        "pre/a.cpp",
        "namespace acme {}\nnamespace legacy { inline int f() { return 1; } }\nint u() { return legacy::f(); }\n",
    );
    fx.write(
        "post/a.cpp",
        "namespace acme {}\nnamespace acme { inline int f() { return 1; } }\nint u() { return acme::f(); }\n",
    );
    fx.write(
        "pre/b.cpp",
        "namespace legacy { inline int g() { return 2; } }\nint v() { return legacy::g(); }\n",
    );
    fx.write(
        "post/b.cpp",
        "namespace acme { inline int g() { return 2; } }\nint v() { return acme::g(); }\n",
    );
    let pre = fx.path("pre");
    let post = fx.path("post");
    for dir in [&pre, &post] {
        assert_clang19_valid(dir, "a.cpp", &[]);
        assert_clang19_valid(dir, "b.cpp", &[]);
    }
    let db = fx.db(
        "cdb.json",
        &[
            ("pre/a.cpp", "clang++ -std=c++20 -c pre/a.cpp"),
            ("pre/b.cpp", "clang++ -std=c++20 -c pre/b.cpp"),
        ],
    );
    let acme = Key {
        kind: KeyKind::Namespace,
        parent: Parent::Root,
        name: Name::Identifier(b"acme".to_vec()),
        disc: None,
    }
    .id();
    let hand = vec![ExistingOpening {
        key: acme,
        file: pre.join("a.cpp").to_str().unwrap().as_bytes().to_vec(),
    }];
    let removed_acme = vec![("removed".to_owned(), "acme".to_owned())];
    let none = |_: &Store, _: &Digest, _: &Plan| {};

    let (v, f) = wp223_tampered_run(&fx, "base", &db, &pre, &post, &hand, &none);
    assert_code(&v, 0, "MF2 baseline: the hand-built entry makes a.cpp verify");
    assert!(f.is_empty(), "{f:?}");
    let (v, f) = wp223_tampered_run(&fx, "stripped", &db, &pre, &post, &[], &none);
    assert_code(&v, 1, "MF2 control: without the entry acme is removed");
    assert_eq!(f, removed_acme);

    let counter = |name: &'static str| {
        move |st: &Store, pid: &Digest, plan: &Plan| {
            wp223_edit_map_shard(st, pid, wp223_observer(plan, "a.cpp"), &|sh| {
                if let Some(c) = sh.counters.iter_mut().find(|c| c.name == name) {
                    c.value = 1;
                } else {
                    sh.counters.push(slip_model::Counter { name: name.into(), value: 1 });
                    sh.counters.sort_by(|a, b| a.name.cmp(&b.name));
                }
            });
        }
    };
    let cases: Vec<(&str, i32, Tamper)> = vec![
        (
            "wrong-digest",
            1,
            Box::new(|st: &Store, pid: &Digest, plan: &Plan| {
                wp223_edit_map_shard(st, pid, wp223_observer(plan, "a.cpp"), &|sh| {
                    sh.owned_lists.as_mut().unwrap().files = Digest([7; 32]);
                });
            }),
        ),
        ("incomplete", 1, Box::new(counter("map.owned.incomplete"))),
        ("unkeyed", 1, Box::new(counter("map.owned.unkeyed"))),
        ("cause", 1, Box::new(counter("map.owned.cause.unaccounted.typeview.extqual_k9_tu"))),
        (
            "no-43",
            1,
            Box::new(|st: &Store, pid: &Digest, plan: &Plan| {
                wp223_edit_map_shard(st, pid, wp223_observer(plan, "a.cpp"), &|sh| {
                    sh.owned_lists = None;
                });
            }),
        ),
        (
            "empty-lists",
            1,
            Box::new(|st: &Store, pid: &Digest, plan: &Plan| {
                wp223_edit_map_shard(st, pid, wp223_observer(plan, "a.cpp"), &|sh| {
                    sh.owned_lists.as_mut().unwrap().lists.clear();
                });
            }),
        ),
        (
            "graft-b",
            1,
            Box::new(|st: &Store, pid: &Digest, plan: &Plan| {
                let ob = wp223_observer(plan, "b.cpp");
                let bytes = st.read_shard(pid, Phase::Map, 0, &ob.id).unwrap().unwrap();
                let lists = Shard::from_bytes(&bytes).unwrap().owned_lists;
                wp223_edit_map_shard(st, pid, wp223_observer(plan, "a.cpp"), &|sh| {
                    assert_eq!(
                        sh.owned_lists.as_ref().unwrap().files,
                        lists.as_ref().unwrap().files,
                        "the grafted section 43 is formed under the same Ownership"
                    );
                    sh.owned_lists.clone_from(&lists);
                });
            }),
        ),
        (
            "missing-blob",
            4,
            Box::new(|st: &Store, pid: &Digest, plan: &Plan| {
                for b in wp223_list_ids(st, pid, wp223_observer(plan, "a.cpp")) {
                    std::fs::remove_file(st.blob_path(&b)).unwrap();
                }
            }),
        ),
        (
            "truncated-blob",
            4,
            Box::new(|st: &Store, pid: &Digest, plan: &Plan| {
                for b in wp223_list_ids(st, pid, wp223_observer(plan, "a.cpp")) {
                    let p = st.blob_path(&b);
                    let bytes = std::fs::read(&p).unwrap();
                    std::fs::write(&p, &bytes[..bytes.len() / 2]).unwrap();
                }
            }),
        ),
        (
            "undecodable-blob",
            4,
            Box::new(|st: &Store, pid: &Digest, plan: &Plan| {
                let g = st.publish_blob(b"garbage").unwrap();
                wp223_edit_map_shard(st, pid, wp223_observer(plan, "a.cpp"), &|sh| {
                    sh.owned_lists.as_mut().unwrap().lists = vec![g];
                });
            }),
        ),
    ];
    for (tag, code, tamper) in &cases {
        let (v, f) = wp223_tampered_run(&fx, tag, &db, &pre, &post, &hand, tamper.as_ref());
        assert_code(&v, *code, &format!("MF2 {tag}"));
        if *code == 1 {
            assert_eq!(f, removed_acme, "MF2 {tag}: inert, the entry does not apply");
        } else {
            let err = String::from_utf8_lossy(&v.stderr);
            assert!(err.contains("owned list"), "MF2 {tag}: the job failure names the list: {err}");
        }
    }
}

/// WP-223 FR2 (re-check b MF3, mutant A3 "`Space::opened` ignored"): an
/// observer's `OwnedList` for `F` can hold `n` with `opened == false`, and
/// then an entry `(U(n), F)` does not apply to that observer. Bug class: a
/// fail-closed check whose only tests reach it from one side (every test's
/// list for `F` either lacked `n` or opened it).
///
/// Shape: `acme` is opened in `g.h` and closed in the shared `f.h`, which
/// declares `acme::x` in between (the namespace's braces lie in two
/// files: clang 19 accepts it). So `a.cpp`'s list for `f.h` holds `acme`
/// with `opened == false` and the candidate `x`. `b.cpp` (`-DB_SIDE`)
/// opens `acme` empty in `f.h` instead: `enumerate` records
/// `(acme, f.h)` from it (and `(acme, g.h)` from `a.cpp`; `x` is listed),
/// and the run verifies. The post adds an empty `namespace acme {}` to
/// `a.cpp`'s side of `f.h`, a neutral edit.
///
/// With only the hand-built entry `(acme, f.h)` (no `enumerate`, so `x` is
/// not listed), `b.cpp` takes the entry and verifies, while `a.cpp`, whose
/// pre-image does not open `acme` in `f.h`, does not: `removed acme` is
/// among its findings (with `x`'s, and `changed u()`, which reads `x`).
/// Under A3 the entry applies to `a.cpp` too (its post opens `acme` in
/// `f.h`), `acme` stays, and `removed acme` is gone.
#[test]
fn wp223_unopened_space_in_pre_list_does_not_activate() {
    use slip_model::declared::ExistingOpening;

    let fx = Fixture::new("wp223-fr2-mf3");
    let g = "namespace acme {\n";
    fx.write("pre/g.h", g);
    fx.write("post/g.h", g);
    fx.write("pre/f.h", "#ifdef B_SIDE\nnamespace acme {}\n#else\nint x = 1;\n}\n#endif\n");
    fx.write(
        "post/f.h",
        "#ifdef B_SIDE\nnamespace acme {}\n#else\nint x = 1;\n}\nnamespace acme {}\n#endif\n",
    );
    fx.write(
        "pre/a.cpp",
        "#include \"g.h\"\n#include \"f.h\"\nnamespace legacy { inline int f() { return 1; } }\nint u() { return legacy::f() + acme::x; }\n",
    );
    fx.write(
        "post/a.cpp",
        "#include \"g.h\"\n#include \"f.h\"\nnamespace acme { inline int f() { return 1; } }\nint u() { return acme::f() + acme::x; }\n",
    );
    fx.write(
        "pre/b.cpp",
        "#include \"f.h\"\nnamespace legacy { inline int g() { return 2; } }\nint v() { return legacy::g(); }\n",
    );
    fx.write(
        "post/b.cpp",
        "#include \"f.h\"\nnamespace acme { inline int g() { return 2; } }\nint v() { return acme::g(); }\n",
    );
    let pre = fx.path("pre");
    let post = fx.path("post");
    for dir in [&pre, &post] {
        assert_clang19_valid(dir, "a.cpp", &["-I."]);
        assert_clang19_valid(dir, "b.cpp", &["-I.", "-DB_SIDE"]);
    }
    let db = fx.db(
        "cdb.json",
        &[
            ("pre/a.cpp", "clang++ -std=c++20 -Ipre -c pre/a.cpp"),
            ("pre/b.cpp", "clang++ -std=c++20 -Ipre -DB_SIDE -c pre/b.cpp"),
        ],
    );
    let file = |rel: &str| pre.join(rel).to_str().unwrap().as_bytes().to_vec();

    // The shape arises from `enumerate`: (acme, f.h) from b.cpp's empty opening.
    let (v, decl_bytes, f) = wp223_run(
        &fx,
        "en",
        &db,
        &pre,
        &post,
        None,
        "relocate legacy => :: acme\nenumerate\n",
        true,
    );
    assert_code(&v, 0, "MF3: with enumerate (x listed) both observers verify");
    assert!(f.is_empty(), "{f:?}");
    let decl = Declared::from_bytes(&decl_bytes).unwrap();
    let files: Vec<&[u8]> = decl.existing_openings().iter().map(|o| o.file.as_slice()).collect();
    assert_eq!(files, vec![file("f.h").as_slice(), file("g.h").as_slice()]);

    // Only (acme, f.h), `x` not listed: b.cpp verifies, a.cpp keeps `removed acme`.
    let acme = Key {
        kind: KeyKind::Namespace,
        parent: Parent::Root,
        name: Name::Identifier(b"acme".to_vec()),
        disc: None,
    }
    .id();
    let hand = vec![ExistingOpening { key: acme, file: file("f.h") }];
    let none = |_: &Store, _: &Digest, _: &Plan| {};
    let (v, f) = wp223_tampered_run(&fx, "hand", &db, &pre, &post, &hand, &none);
    assert_code(&v, 1, "MF3: a.cpp does not verify");
    let err = String::from_utf8_lossy(&v.stderr);
    assert!(err.contains("pre/a.cpp: "), "{err}");
    assert!(!err.contains("pre/b.cpp: "), "MF3: b.cpp takes the entry and verifies: {err}");
    let got: BTreeSet<(String, String)> = f.into_iter().collect();
    let want: BTreeSet<(String, String)> = [
        ("changed", "<order>"),
        ("changed", "u()"),
        ("removed", "acme"),
        ("removed", "acme::x"),
        ("added", "acme::x"),
    ]
    .into_iter()
    .map(|(k, n)| (k.to_owned(), n.to_owned()))
    .collect();
    assert_eq!(
        got, want,
        "MF3: the entry does not apply to a.cpp, whose f.h list does not open acme"
    );

    // Control: without the entry b.cpp loses its acme too.
    let (v, _) = wp223_tampered_run(&fx, "stripped", &db, &pre, &post, &[], &none);
    assert_code(&v, 1, "MF3 control");
    let err = String::from_utf8_lossy(&v.stderr);
    assert!(err.contains("pre/b.cpp: "), "MF3 control: b.cpp needs the entry: {err}");
}

/// WP-223 re-check c MF1 (kills mutant V3: `slip declare` skipping
/// `active_existing_openings` when resolving post-image `kept`/`created`
/// lines): in the WA1 shape (`f.h` has `#ifdef X namespace acme {} #endif` +
/// `legacy`; `a.cpp` has `-DX`, `b.cpp` does not; post adds `acme::fresh()`),
/// `relocate legacy => :: acme` / `enumerate` / `created acme` MUST fail with
/// `ambiguous` because `a.cpp` keeps `acme` under its unmapped key while
/// `b.cpp` (filtered to empty `active_openings`) maps `acme` to `legacy`.
/// Under V3 (unfiltered), `b.cpp` also keeps `acme` unmapped, giving 1 key
/// and exit 0. Control without `enumerate`: exits 0 with `created 1`.
/// (WP-220 merge: a namespace is never `kept` (`spec/verify.md` §2.3), so
/// the post-image resolution these tests pin is reached through `created`;
/// a post-image-only member through `placed`.)
#[test]
fn wp223_declare_filters_kept_resolution() {
    let fx = Fixture::new("wp223-c-mf1");
    let pre_h = "#pragma once\n#ifdef X\nnamespace acme {}\n#endif\nnamespace legacy { inline int f() { return 1; } }\n";
    let post_h = "#pragma once\n#ifdef X\nnamespace acme {}\n#endif\nnamespace acme { inline int f() { return 1; } inline int fresh() { return 3; } }\n";
    let pre_tu = "#include \"f.h\"\nint u() { return legacy::f(); }\n";
    let post_tu = "#include \"f.h\"\nint u() { return acme::f(); }\n";
    fx.write("pre/f.h", pre_h);
    fx.write("pre/a.cpp", pre_tu);
    fx.write("pre/b.cpp", pre_tu);
    fx.write("post/f.h", post_h);
    fx.write("post/a.cpp", post_tu);
    fx.write("post/b.cpp", post_tu);
    let pre = fx.path("pre");
    let post = fx.path("post");
    for dir in [&pre, &post] {
        assert_clang19_valid(dir, "a.cpp", &["-I.", "-DX"]);
        assert_clang19_valid(dir, "b.cpp", &["-I."]);
    }
    let db = fx.db(
        "cdb.json",
        &[
            ("pre/a.cpp", "clang++ -std=c++20 -Ipre -DX -c pre/a.cpp"),
            ("pre/b.cpp", "clang++ -std=c++20 -Ipre -c pre/b.cpp"),
        ],
    );
    let store = fx.path("store");
    let parsed = fx.slip(&["parse", "--db", s(&db), "--store", s(&store), "--owned", s(&pre)]);
    assert_code(&parsed, 0, "mf1 parse");
    let plan_s = parse_hex_line(&parsed.stdout, "plan ").to_string();

    // With `enumerate`: `a.cpp` has active `(acme, f.h)` -> unmapped `acme`;
    // `b.cpp` has empty active openings -> mapped `acme` -> 2 keys -> ambiguous.
    let txt_enum = fx.write("enum.txt", "relocate legacy => :: acme\nenumerate\ncreated acme\n");
    let out_enum = fx.path("enum.decl");
    let d_enum = fx.slip(&[
        "declare",
        "--plan",
        &plan_s,
        "--from",
        s(&txt_enum),
        "--out",
        s(&out_enum),
        "--owned",
        s(&pre),
        "--root",
        s(&pre),
        "--post",
        s(&post),
        "--store",
        s(&store),
    ]);
    assert_code(&d_enum, 1, "MF1: created acme with enumerate must fail as ambiguous (kills V3)");
    let err = String::from_utf8_lossy(&d_enum.stderr);
    assert!(
        err.contains(
            "ambiguous: units named `acme` in the post-images have 2 keys, of the kinds namespace, namespace"
        ),
        "unexpected declare stderr:\n{err}"
    );
    assert!(!out_enum.exists(), "declare must write nothing on ambiguity");

    // Control without `enumerate`: neither observer has an opening -> 1 key -> exit 0, `created 1`.
    let txt_no = fx.write("noenum.txt", "relocate legacy => :: acme\ncreated acme\n");
    let out_no = fx.path("noenum.decl");
    let d_no = fx.slip(&[
        "declare",
        "--plan",
        &plan_s,
        "--from",
        s(&txt_no),
        "--out",
        s(&out_no),
        "--owned",
        s(&pre),
        "--root",
        s(&pre),
        "--post",
        s(&post),
        "--store",
        s(&store),
    ]);
    assert_code(&d_no, 0, "MF1 control: without enumerate created acme has 1 key");
    let out = String::from_utf8_lossy(&d_no.stdout);
    assert!(out.contains("created 1\n"), "expected `created 1` in stdout:\n{out}");
}

/// WP-223 re-check c MF1 variants of `slip declare`'s post-image resolution
/// under `active_existing_openings`:
/// 1. `created acme::fresh()` under the WA1 conditional opening: single mapped
///    key across both observers, `declare` exits 0 (`created 1`) and `verify`
///    returns `verified`;
/// 2. nested empty conditional destination `created acme::v2`: `declare` with
///    `enumerate` exits 1 (`ambiguous: ... 2 keys, of the kinds namespace, namespace`),
///    control without `enumerate` exits 0 (`created 1`) — also kills V3;
/// 3. `placed acme::fresh()` (a non-namespace member under the conditional opening):
///    `existing_openings` is presence-only so `acme::fresh()` keeps 1 key across
///    both observers (`declare` exits 0, `kept 1`).
#[test]
#[allow(
    clippy::too_many_lines,
    reason = "3 permanent non-zz variants of declare post-image filtering"
)]
fn wp223_declare_filter_variants() {
    // Variant 1 & Variant 3: `created acme::fresh()` (verifies) and `placed acme::fresh()` (1 key).
    {
        let fx = Fixture::new("wp223-c-mf1-v1v3");
        let pre_h = "#pragma once\n#ifdef X\nnamespace acme {}\n#endif\nnamespace legacy { inline int f() { return 1; } }\n";
        let post_h = "#pragma once\n#ifdef X\nnamespace acme {}\n#endif\nnamespace acme { inline int f() { return 1; } inline int fresh() { return 3; } }\n";
        let pre_tu = "#include \"f.h\"\nint u() { return legacy::f(); }\n";
        let post_tu = "#include \"f.h\"\nint u() { return acme::f(); }\n";
        fx.write("pre/f.h", pre_h);
        fx.write("pre/a.cpp", pre_tu);
        fx.write("pre/b.cpp", pre_tu);
        fx.write("post/f.h", post_h);
        fx.write("post/a.cpp", post_tu);
        fx.write("post/b.cpp", post_tu);
        let pre = fx.path("pre");
        let post = fx.path("post");
        let db = fx.db(
            "cdb.json",
            &[
                ("pre/a.cpp", "clang++ -std=c++20 -Ipre -DX -c pre/a.cpp"),
                ("pre/b.cpp", "clang++ -std=c++20 -Ipre -c pre/b.cpp"),
            ],
        );

        // Variant 1: `created acme::fresh()` declares 1 created unit and verifies both observers.
        let (v, decl_bytes, findings) = wp223_run(
            &fx,
            "created",
            &db,
            &pre,
            &post,
            None,
            "relocate legacy => :: acme\nenumerate\ncreated acme::fresh()\n",
            true,
        );
        assert_code(&v, 0, "V1: created acme::fresh() under conditional opening must verify");
        assert!(findings.is_empty(), "{findings:?}");
        let decl = Declared::from_bytes(&decl_bytes).unwrap();
        assert_eq!(decl.created().len(), 1);
        assert_eq!(decl.existing_openings().len(), 1);

        // Variant 3: `placed acme::fresh()` resolves cleanly to 1 key across both observers.
        let store = fx.path("store-v3");
        let parsed = fx.slip(&["parse", "--db", s(&db), "--store", s(&store), "--owned", s(&pre)]);
        assert_code(&parsed, 0, "v3 parse");
        let plan_s = parse_hex_line(&parsed.stdout, "plan ").to_string();
        let txt = fx.write(
            "kept-fresh.txt",
            "relocate legacy => :: acme\nenumerate\nplaced acme::fresh()\n",
        );
        let out_p = fx.path("kept-fresh.decl");
        let d = fx.slip(&[
            "declare",
            "--plan",
            &plan_s,
            "--from",
            s(&txt),
            "--out",
            s(&out_p),
            "--owned",
            s(&pre),
            "--root",
            s(&pre),
            "--post",
            s(&post),
            "--store",
            s(&store),
        ]);
        assert_code(&d, 0, "V3: placed acme::fresh() has 1 key (presence-only opening)");
        let stdout = String::from_utf8_lossy(&d.stdout);
        assert!(stdout.contains("kept 1\n"), "stdout:\n{stdout}");
        assert!(stdout.contains("existing_openings 1\n"), "stdout:\n{stdout}");
    }

    // Variant 2: nested empty conditional destination `acme::v2` with `created acme::v2`.
    {
        let fx = Fixture::new("wp223-c-mf1-v2-nested");
        let pre_h = "#pragma once\n#ifdef X\nnamespace acme { namespace v2 {} }\n#endif\nnamespace legacy { inline int f() { return 1; } }\n";
        let post_h = "#pragma once\n#ifdef X\nnamespace acme { namespace v2 {} }\n#endif\nnamespace acme::v2 { inline int f() { return 1; } }\n";
        let pre_tu = "#include \"f.h\"\nint u() { return legacy::f(); }\n";
        let post_tu = "#include \"f.h\"\nint u() { return acme::v2::f(); }\n";
        fx.write("pre/f.h", pre_h);
        fx.write("pre/a.cpp", pre_tu);
        fx.write("pre/b.cpp", pre_tu);
        fx.write("post/f.h", post_h);
        fx.write("post/a.cpp", post_tu);
        fx.write("post/b.cpp", post_tu);
        let pre = fx.path("pre");
        let post = fx.path("post");
        for dir in [&pre, &post] {
            assert_clang19_valid(dir, "a.cpp", &["-I.", "-DX"]);
            assert_clang19_valid(dir, "b.cpp", &["-I."]);
        }
        let db = fx.db(
            "cdb.json",
            &[
                ("pre/a.cpp", "clang++ -std=c++20 -Ipre -DX -c pre/a.cpp"),
                ("pre/b.cpp", "clang++ -std=c++20 -Ipre -c pre/b.cpp"),
            ],
        );
        let store = fx.path("store");
        let parsed = fx.slip(&["parse", "--db", s(&db), "--store", s(&store), "--owned", s(&pre)]);
        assert_code(&parsed, 0, "v2 parse");
        let plan_s = parse_hex_line(&parsed.stdout, "plan ").to_string();

        let txt_enum =
            fx.write("enum.txt", "relocate legacy => acme :: v2\nenumerate\ncreated acme::v2\n");
        let out_enum = fx.path("enum.decl");
        let d_enum = fx.slip(&[
            "declare",
            "--plan",
            &plan_s,
            "--from",
            s(&txt_enum),
            "--out",
            s(&out_enum),
            "--owned",
            s(&pre),
            "--root",
            s(&pre),
            "--post",
            s(&post),
            "--store",
            s(&store),
        ]);
        assert_code(
            &d_enum,
            1,
            "V2: nested created acme::v2 with enumerate must fail as ambiguous",
        );
        let err = String::from_utf8_lossy(&d_enum.stderr);
        assert!(
            err.contains(
                "ambiguous: units named `acme::v2` in the post-images have 2 keys, of the kinds namespace, namespace"
            ),
            "unexpected stderr:\n{err}"
        );

        let txt_no = fx.write("noenum.txt", "relocate legacy => acme :: v2\ncreated acme::v2\n");
        let out_no = fx.path("noenum.decl");
        let d_no = fx.slip(&[
            "declare",
            "--plan",
            &plan_s,
            "--from",
            s(&txt_no),
            "--out",
            s(&out_no),
            "--owned",
            s(&pre),
            "--root",
            s(&pre),
            "--post",
            s(&post),
            "--store",
            s(&store),
        ]);
        assert_code(&d_no, 0, "V2 control: without enumerate created acme::v2 has 1 key");
        assert!(String::from_utf8_lossy(&d_no.stdout).contains("created 1\n"));
    }
}

/// WP-223 re-check c SF1: `slip check --declared` with a `DECL` v6 container
/// filters `existing_openings` against the run's own round (`params.pre =
/// input.round`), NOT round 0:
/// - Round 1: both `a.cpp` (`-DX`, section 43 opens `acme` in `f.h`) and
///   `b.cpp` (no `-DX`, section 43 does not open `acme`) verify (`verified 2`,
///   `binding.pre == 1`);
/// - Round 2: `a.cpp`'s round-2 map shard has section 43 removed while round 0
///   and round 1 keep it -> `a.cpp` mismatches (`verified 1, mismatch 1`),
///   proving `check --declared` reads `params.pre = input.round`.
#[test]
#[allow(clippy::too_many_lines, reason = "end-to-end slip check --declared across rounds 1 and 2")]
fn wp223_check_declared_filters_against_round_map_shard() {
    use slip_exec::store::{Access, Object, Store};
    use slip_model::edits::{
        Claim, Edits, Piece, Reason, Role, SCHEME as EDITS_SCHEME, Stance, Subject, tiers,
    };
    use slip_model::formats::content_id;
    use slip_model::hash::content_digest;
    use slip_model::transform::{Ownership, Script, Transform, TransformKind};
    use slip_model::transform_run::TransformRun;
    use slip_model::{FileRef, Phase, Plan, RunRecord, Shard};

    let fx = Fixture::new("wp223-c-sf1-check");
    let pre_h = "#pragma once\n#ifdef X\nnamespace acme {}\n#endif\nnamespace legacy { inline int f() { return 1; } }\n";
    let post_h = "#pragma once\n#ifdef X\nnamespace acme {}\n#endif\nnamespace acme { inline int f() { return 1; } }\n";
    let pre_tu = "#include \"f.h\"\nint u() { return legacy::f(); }\n";
    let post_tu = "#include \"f.h\"\nint u() { return acme::f(); }\n";
    fx.write("pre/f.h", pre_h);
    fx.write("pre/a.cpp", pre_tu);
    fx.write("pre/b.cpp", pre_tu);
    fx.write("post/f.h", post_h);
    fx.write("post/a.cpp", post_tu);
    fx.write("post/b.cpp", post_tu);
    let pre = fx.path("pre");
    let post = fx.path("post");
    let db = fx.db(
        "cdb.json",
        &[
            ("pre/a.cpp", "clang++ -std=c++20 -Ipre -DX -c pre/a.cpp"),
            ("pre/b.cpp", "clang++ -std=c++20 -Ipre -c pre/b.cpp"),
        ],
    );
    let store_path = fx.path("store");
    let parsed = fx.slip(&["parse", "--db", s(&db), "--store", s(&store_path), "--owned", s(&pre)]);
    assert_code(&parsed, 0, "sf1 parse");
    let plan_id = parse_hex_line(&parsed.stdout, "plan ");
    let plan_s = plan_id.to_string();

    let txt = fx.write("d.txt", "relocate legacy => :: acme\nenumerate\n");
    let decl_path = fx.path("d.decl");
    let d_out = fx.slip(&[
        "declare",
        "--plan",
        &plan_s,
        "--from",
        s(&txt),
        "--out",
        s(&decl_path),
        "--owned",
        s(&pre),
        "--root",
        s(&pre),
        "--post",
        s(&post),
        "--store",
        s(&store_path),
    ]);
    assert_code(&d_out, 0, "sf1 declare");
    let decl = Declared::from_bytes(&std::fs::read(&decl_path).unwrap()).unwrap();
    assert_eq!(decl.existing_openings().len(), 1);

    let store = Store::open(&store_path, Access::Exclusive).unwrap();
    let plan = Plan::from_bytes(&std::fs::read(store.plan_path(&plan_id)).unwrap()).unwrap();
    let r0_run_bytes = store.latest_run(&plan_id, Phase::Map).unwrap().unwrap();
    let r0_run = RunRecord::from_bytes(&r0_run_bytes).unwrap();

    // Publish a script transform covering `pre/` and build `Edits` claims replacing `legacy` -> `acme`.
    let transform = Transform {
        kind: TransformKind::Script,
        ownership: Ownership {
            owned: vec![pre.to_str().unwrap().as_bytes().to_vec()],
            readonly: Vec::new(),
            rebuilt: Vec::new(),
        },
        indivisible: false,
        rename: None,
        script: Some(Script {
            id: Digest([0x22; 32]),
            file: pre.join("t.cc").to_str().unwrap().as_bytes().to_vec(),
            options: Vec::new(),
            steps: 1 << 20,
            bytes: 1 << 20,
            depth: 64,
        }),
    };
    let transform_id = store.publish_object(Object::Transform, &transform.to_bytes()).unwrap();

    let legacy_key = Key {
        kind: KeyKind::Namespace,
        parent: Parent::Root,
        name: Name::Identifier(b"legacy".to_vec()),
        disc: None,
    }
    .id();
    let file_ref = |rel: &str, text: &str| FileRef {
        path: pre.join(rel).to_str().unwrap().as_bytes().to_vec(),
        size: text.len() as u64,
        content: content_digest(text.as_bytes()),
    };
    let make_edits = |main_rel: &str| -> Edits {
        let mut file_entries =
            vec![(file_ref(main_rel, pre_tu), pre_tu), (file_ref("f.h", pre_h), pre_h)];
        file_entries.sort_by(|a, b| a.0.path.cmp(&b.0.path));
        let mut claims: Vec<Claim> = file_entries
            .iter()
            .enumerate()
            .map(|(idx, (_, text))| {
                let off = text.find("legacy").unwrap() as u64;
                Claim {
                    file: idx as u64,
                    lo: off,
                    hi: off + 6,
                    stance: Stance::Replace,
                    pieces: vec![Piece::Literal(b"acme".to_vec())],
                    subjects: vec![legacy_key],
                    reason: Reason::None,
                    tiers: tiers::T0,
                    macro_site: None,
                    votes: 1,
                    notes: Vec::new(),
                }
            })
            .collect();
        claims.sort_by(Claim::cmp_key);
        Edits {
            scheme: EDITS_SCHEME,
            transform: transform_id,
            failure: None,
            files: file_entries.into_iter().map(|(f, _)| f).collect(),
            subjects: vec![Subject {
                id: legacy_key,
                rule: None,
                role: Role::Seed,
                of: Vec::new(),
                flags: 0,
                display: "legacy".to_owned(),
            }],
            links: Vec::new(),
            claims,
            groups: Vec::new(),
            reports: Vec::new(),
            changed: Vec::new(),
            renamed: Vec::new(),
            instances: Vec::new(),
            insertions: Vec::new(),
            insert_groups: Vec::new(),
        }
    };
    let a_id = wp223_observer(&plan, "a.cpp").id;
    let edits_a = make_edits("a.cpp");
    let edits_b = make_edits("b.cpp");

    let publish_round = |round: u64, strip_a_owned_lists: bool| {
        let mut round_rec = r0_run.clone();
        round_rec.run.round = round;
        round_rec.run.started_unix_ns += round;
        let mut shard_ids = std::collections::HashMap::new();
        for o in &plan.observers {
            let bytes = store.read_shard(&plan_id, Phase::Map, 0, &o.id).unwrap().unwrap();
            let mut sh = Shard::from_bytes(&bytes).unwrap();
            sh.round = round;
            sh.edits = Some(if o.id == a_id { edits_a.clone() } else { edits_b.clone() });
            if strip_a_owned_lists && o.id == a_id {
                sh.owned_lists = None;
            }
            let sh_bytes = sh.to_bytes();
            let sh_id = content_id(&sh_bytes).unwrap();
            store.publish_shard(&plan_id, Phase::Map, round, &o.id, &sh_bytes).unwrap();
            shard_ids.insert(o.id, sh_id);
        }
        for job in &mut round_rec.jobs {
            job.shard = shard_ids.get(&job.observer).copied();
        }
        store
            .publish_run(
                &plan_id,
                Phase::Map,
                round,
                round_rec.run.started_unix_ns,
                &round_rec.to_bytes(),
            )
            .unwrap();
        let tr = TransformRun {
            tool_slip: round_rec.run.tool_slip.clone(),
            tool_kiln: round_rec.run.tool_kiln.clone(),
            plan: plan_id,
            round,
            transform: transform_id,
            edits: None,
            declared: None,
            overlay: None,
            result: None,
            started_unix_ns: round_rec.run.started_unix_ns,
            wall_ns: 1,
            steps: Vec::new(),
        };
        store
            .publish_transform_run(&plan_id, round, round_rec.run.started_unix_ns, &tr.to_bytes())
            .unwrap();
    };

    publish_round(1, false);
    publish_round(2, true);
    drop(store);

    let red1 = fx.slip(&["reduce", "--plan", &plan_s, "--round", "1", "--store", s(&store_path)]);
    assert_code(&red1, 0, "sf1 reduce round 1");
    let set_r1 = parse_hex_line(&red1.stdout, "edits ");

    let red2 = fx.slip(&["reduce", "--plan", &plan_s, "--round", "2", "--store", s(&store_path)]);
    assert_code(&red2, 0, "sf1 reduce round 2");
    let set_r2 = parse_hex_line(&red2.stdout, "edits ");

    // Round 1: both `a.cpp` (-DX) and `b.cpp` (no -DX) verify cleanly via `check --declared`.
    let c1 = fx.slip(&[
        "check",
        "--plan",
        &plan_s,
        "--round",
        "1",
        "--edits",
        &set_r1.to_string(),
        "--declared",
        s(&decl_path),
        "--store",
        s(&store_path),
    ]);
    assert_code(&c1, 0, "SF1: check --declared on round 1 must verify both observers");
    let out1 = String::from_utf8_lossy(&c1.stdout);
    assert!(out1.contains("verified 2, unchanged 0, mismatch 0"), "stdout:\n{out1}");

    // Confirm verify shards in round 1 carry `binding.pre == 1`.
    let store = Store::open(&store_path, Access::Shared).unwrap();
    for o in &plan.observers {
        let bytes = store.read_shard(&plan_id, Phase::Verify, 1, &o.id).unwrap().unwrap();
        let sh = Shard::from_bytes(&bytes).unwrap();
        assert_eq!(sh.binding.unwrap().pre, 1);
    }
    drop(store);

    // Round 2: `a.cpp`'s round-2 map shard lacks section 43 (round 0 & 1 still have it) ->
    // `a.cpp` mismatches (`verified 1, mismatch 1`), proving filter reads `params.pre = input.round`.
    let c2 = fx.slip(&[
        "check",
        "--plan",
        &plan_s,
        "--round",
        "2",
        "--edits",
        &set_r2.to_string(),
        "--declared",
        s(&decl_path),
        "--store",
        s(&store_path),
    ]);
    assert_code(
        &c2,
        1,
        "SF1: check --declared on round 2 must read round 2's map shard, not round 0",
    );
    let out2 = String::from_utf8_lossy(&c2.stdout);
    assert!(out2.contains("verified 1, unchanged 0, mismatch 1"), "stdout:\n{out2}");
}

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;
