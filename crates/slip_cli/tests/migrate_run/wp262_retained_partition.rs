//! The in-place projection in a round with a refused opening answers for that
//! round's partition only (`spec/migrate.md` §11.13, WP-262).
use slip_model::Shard;
use slip_model::edits::{Piece, Stance};

use super::wp438_judge::run_with_options;
use super::*;

// Round 1 refuses this header's opening at its mixed `#if 1` envelope
// (`Tag` moves, `hold()` stays; WP-218). Round 1 pins `Tag`, so round 2 has
// no refused opening.
const MIXED: &str = "#pragma once
namespace legacy {
#if 1
struct Tag {};
int hold() { return 7; }
#endif
int later_hold() { return 1; }
}
";

// `stay()` stays while `Base` moves, so `Base` needs the image path `acme`.
// The admitting lookup pastes a new `acme` opening at file scope, which
// would shift the line-number paste, so only Kiln's in-place projection of
// the planned renames can certify the site (WP-259).
const SOURCE: &str = "#define CAT0(a,b) a##b
#define CAT(a,b) CAT0(a,b)
#include \"memory.h\"
namespace legacy { struct Base { int v = 1; }; }
namespace legacy { int stay() { Base b; return b.v - 1; } }
int CAT(marker_,__LINE__);
int main() { return legacy::stay() + legacy::hold() - 7 + marker_6; }
";

// As `SOURCE`, with a second use of `Base` that cannot be edited (a comment
// inside the qualified name) and a function that moves. The second use's
// round-1 refusal pins `Base`, so round 2's partition keeps `Base` in
// `legacy`, where round 1's moved it to `acme`.
const PINNED: &str = "#define CAT0(a,b) a##b
#define CAT(a,b) CAT0(a,b)
#include \"memory.h\"
namespace legacy { struct Base { int v = 1; }; }
namespace legacy { int stay() { Base b; return b.v - 1; } }
namespace legacy { int go() { return 0; } }
int other() { legacy:: /* kept */ Base b; return b.v - 1; }
int CAT(marker_,__LINE__);
int main() { return legacy::stay() + other() + legacy::go() + legacy::hold() - 7 + marker_8; }
";

const POLICY: &str = "stay legacy::stay()\nstay legacy::hold()\nstay legacy::later_hold()\n";

/// The byte range of `Base` in `stay()`'s `Base b;`.
fn stay_site(source: &str) -> (u64, u64) {
    let lo = source.find("{ Base b;").unwrap() + 2;
    (lo as u64, lo as u64 + 4)
}

fn rounds(summary: &Value) -> &[Value] {
    get_field(summary, "rounds").and_then(Value::as_array).unwrap()
}

fn pinned(summary: &Value, class: &str) -> Option<u64> {
    let census = get_field(summary, "stayer_census")?;
    get_u64(get_field(census, "pinned_by_class")?, class)
}

fn text(pieces: &[Piece]) -> String {
    let mut out = String::new();
    for piece in pieces {
        match piece {
            Piece::Literal(bytes) => out.push_str(&String::from_utf8_lossy(bytes)),
            Piece::Spelled { text, .. }
            | Piece::Identifier { text, .. }
            | Piece::Dependent { text, .. } => out.push_str(&String::from_utf8_lossy(text)),
            Piece::Copy(_) => out.push_str("<copy>"),
        }
    }
    out
}

/// A claim as the tests read it: path, range, stance and replacement text.
type Read = (String, u64, u64, Stance, String);

/// Every claim in round `round`'s own map shard of `observer`.
fn shard_claims(store: &Path, summary: &Value, round: u64, observer: &Digest) -> Vec<Read> {
    let plan = Digest::from_hex(get_str(summary, "plan").unwrap()).unwrap();
    let store = Store::open(store, Access::Shared).unwrap();
    let bytes = store.read_shard(&plan, Phase::Map, round, observer).unwrap().unwrap();
    let edits = Shard::from_bytes(&bytes).unwrap().edits.unwrap();
    edits
        .claims
        .iter()
        .map(|claim| {
            let file = &edits.files[usize::try_from(claim.file).unwrap()];
            let path = String::from_utf8_lossy(&file.path).into_owned();
            (path, claim.lo, claim.hi, claim.stance, text(&claim.pieces))
        })
        .collect()
}

/// Every claim in round `round`'s own map shards in `store` on the file
/// ending in `suffix`: its range, stance and replacement text.
fn store_claims(
    store: &Path,
    summary: &Value,
    round: u64,
    suffix: &str,
) -> Vec<(u64, u64, Stance, String)> {
    let basis = BasisRoot::from_bytes(&fs::read(store.join("basis.1")).unwrap()).unwrap();
    let mut out = Vec::new();
    for observer in basis.observers {
        for (path, lo, hi, stance, text) in shard_claims(store, summary, round, &observer) {
            if path.ends_with(suffix) {
                out.push((lo, hi, stance, text));
            }
        }
    }
    out
}

/// [`store_claims`] of a run under `root/store`.
fn round_claims(
    root: &Path,
    summary: &Value,
    round: u64,
    suffix: &str,
) -> Vec<(u64, u64, Stance, String)> {
    store_claims(&root.join("store"), summary, round, suffix)
}

/// Round `round`'s claims at `stay()`'s `Base`.
fn site_claims(root: &Path, summary: &Value, round: u64, source: &str) -> Vec<(Stance, String)> {
    let (lo, hi) = stay_site(source);
    round_claims(root, summary, round, "/m.cpp")
        .into_iter()
        .filter(|c| c.0 == lo && c.1 == hi)
        .map(|c| (c.2, c.3))
        .collect()
}

/// Whether round `round` refuses `memory.h`'s opening: the header holds only
/// the opening and members that stay, so a refusal there is the opening's.
fn refuses_opening(root: &Path, summary: &Value, round: u64) -> bool {
    round_claims(root, summary, round, "/memory.h").iter().any(|c| c.2 == Stance::Refuse)
}

fn certified(claims: &[(Stance, String)]) -> bool {
    claims == [(Stance::Replace, "::acme::Base".to_owned())]
}

/// The lifted guard: round 1 refuses `memory.h`'s opening, and its in-place
/// projection still certifies `Base` in `stay()` against round 1's renames.
/// No pin and no judge offer is needed; the site moves and the image compiles.
#[test]
fn wp262_refused_round_session_certifies_the_site() {
    let root = test_root("wp262-refused-round-session");
    let summary = run_with_options(&root, "0", SOURCE, POLICY, &[("memory.h", MIXED)], &[]);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert!(refuses_opening(&root, &summary, 1), "{summary:?}");
    let claims = site_claims(&root, &summary, 1, SOURCE);
    assert!(certified(&claims), "{claims:?}");
    let last = rounds(&summary).len() as u64;
    assert!(!refuses_opening(&root, &summary, last), "{summary:?}");
    assert!(certified(&site_claims(&root, &summary, last, SOURCE)), "{summary:?}");
    assert_eq!(pinned(&summary, "spell_rejected:admit_image_lookup_failed"), None, "{summary:?}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+namespace acme { struct Base"), "{patch}");
    assert!(patch.contains("::acme::Base b;"), "{patch}");
    wp343_compile_image(
        "wp262-refused-round-session",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp"],
        &patch,
    );
}

/// Rounds 1 and 2 have different partitions. Round 1 certifies `::acme::Base`
/// at `stay()` against its own partition, while another site's refusal pins
/// `Base`. Under round 2's partition `Base` stays in `legacy`, so the round-1
/// spelling would name nothing. Round 2 plans the site again and keeps it.
#[test]
fn wp262_round_two_partition_reevaluates_a_round_one_certificate() {
    let root = test_root("wp262-round-two-partition");
    let summary = run_with_options(&root, "0", PINNED, POLICY, &[("memory.h", MIXED)], &[]);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert!(refuses_opening(&root, &summary, 1), "{summary:?}");
    let first = site_claims(&root, &summary, 1, PINNED);
    assert!(certified(&first), "round 1 certifies against its own partition: {first:?}");
    assert!(pinned(&summary, "comment_in_name").is_some_and(|n| n > 0), "{summary:?}");
    // Round 2 is the round that ships, right after the round-1 certificate.
    assert_eq!(rounds(&summary).len(), 2, "{summary:?}");
    assert!(!refuses_opening(&root, &summary, 2), "{summary:?}");
    let second = site_claims(&root, &summary, 2, PINNED);
    assert!(
        second.iter().all(|(stance, _)| *stance != Stance::Replace),
        "round 2 answers for its own partition: {second:?}"
    );
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"), "{summary:?}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+namespace acme { int go()"), "{patch}");
    assert!(patch.contains(" namespace legacy { int stay() { Base b;"), "{patch}");
    assert!(!patch.contains("acme::Base"), "{patch}");
    assert!(!patch.contains("namespace acme { struct Base"), "{patch}");
    wp343_compile_image(
        "wp262-round-two-partition",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp"],
        &patch,
    );
}

/// The last round still has the refused opening (`--max-rounds 1`). Its
/// session certifies `Base` in that round, but a round with a refused opening
/// never publishes: nothing is applied.
#[test]
fn wp262_last_round_with_a_refused_opening_publishes_nothing() {
    let root = test_root("wp262-last-round-refused");
    let summary = run_with_options(
        &root,
        "0",
        SOURCE,
        POLICY,
        &[("memory.h", MIXED)],
        &["--max-rounds", "1"],
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("max_rounds"), "{summary:?}");
    assert_eq!(rounds(&summary).len(), 1, "{summary:?}");
    assert!(refuses_opening(&root, &summary, 1), "{summary:?}");
    let claims = site_claims(&root, &summary, 1, SOURCE);
    assert!(certified(&claims), "{claims:?}");
    assert_ne!(get_str(&summary, "plan_state"), Some("complete"), "{summary:?}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    assert!(!patch.contains("acme"), "{patch}");
}

// A8-style gate reader (WP-250): `main.cpp` reads `moved_remark` through a
// read-only header that no edit can requalify, so its first image does not
// parse. The gate pins `moved_remark` and freezes `main.cpp`, and from then
// on the round withholds its claims (it reads as a failed map).
const RO_H: &str = "#pragma once
namespace legacy {
namespace remarks {
struct P { int v; };
}
}
";

const USE_H: &str = "#pragma once
inline int use_it() { return remarks::moved_remark(); }
";

const API_H: &str = "#pragma once
namespace legacy {
namespace remarks {
inline int moved_remark() { return 4; }
}
}
";

// Only `main.cpp` (which defines `IN_R`) reads this header's code. Once
// `main.cpp` is frozen, S8 keeps what it names (`rhold()`, `rlater()`,
// `stay_h()`), so its opening's `#if 1` envelope is mixed (`RTag` moves) and
// `main.cpp` refuses that opening in every later round, the shipped one
// included: its pins never reach the fold. `Base` still moves in its plan, so
// its session certifies `::acme::Base` in `stay_h()` in those rounds.
const SHARED_H: &str = "#pragma once
#ifdef IN_R
namespace legacy {
#if 1
struct RTag {};
inline int rhold() { return 7; }
#endif
inline int rlater() { return 1; }
}
namespace legacy { struct Base { int v = 1; }; }
namespace legacy { inline int stay_h() { Base b; return b.v - 1; } }
#endif
";

const TOOLS_H: &str = "#pragma once
namespace legacy {
namespace tools {
inline int tool() { return 2; }
}
}
";

const READER: &str = "#define IN_R
#include \"dep/ro.h\"
#include \"api.h\"
#include \"h.h\"
using namespace legacy;
using namespace legacy::remarks;
#include \"dep/use.h\"
int main() { return (use_it() == 4 && rhold() == 7 && rlater() == 1 && stay_h() == 0) ? 0 : 1; }
";

const OTHER: &str = "#include \"api.h\"
#include \"h.h\"
#include \"tools.h\"
int z() { return legacy::remarks::moved_remark() + legacy::tools::tool(); }
";

/// `migrate run` over `files` with the units `tus` and no policy; the
/// summary.
fn run_units(root: &Path, files: &[(&str, &str)], tus: &[&str]) -> Value {
    let src = root.join("src");
    fs::create_dir_all(src.join("dep")).unwrap();
    for (path, text) in files {
        fs::write(src.join(path), text).unwrap();
    }
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), tus);
    let policy = root.join("policy.txt");
    fs::write(&policy, "").unwrap();
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    for (flag, path) in [
        ("--db", cdb.as_path()),
        ("--owned", &src),
        ("--readonly", &src.join("dep")),
        ("--policy", &policy),
        ("--store", &root.join("store")),
        ("--patch", &root.join("final.patch")),
        ("--vfs", &root.join("vfs.json")),
        ("--declared", &root.join("declared.decl")),
        ("--summary", &root.join("summary.json")),
        ("--relative-to", &src),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "migrate run: {out}\n{err}");
    json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap()
}

/// A converged run whose shipped round has a refused opening: in a reader
/// that the publication gate withholds. That reader's session certifies
/// `::acme::Base` in the shipped round against its own plan, and none of its
/// claims reach the patch. The others' image publishes and compiles.
#[test]
fn wp262_withheld_reader_refuses_an_opening_in_the_shipped_round() {
    let root = test_root("wp262-withheld-reader");
    let summary = run_units(
        &root,
        &[
            ("dep/ro.h", RO_H),
            ("dep/use.h", USE_H),
            ("api.h", API_H),
            ("h.h", SHARED_H),
            ("tools.h", TOOLS_H),
            ("main.cpp", READER),
            ("other.cpp", OTHER),
        ],
        &["main.cpp", "other.cpp"],
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    let Some(Value::Array(frozen)) = get_field(&summary, "frozen_observers") else {
        panic!("{summary:?}")
    };
    assert_eq!(frozen.len(), 1, "{summary:?}");
    assert_eq!(get_str(&frozen[0], "cause"), Some("verify_rejected"), "{summary:?}");
    assert!(get_str(&frozen[0], "main_path").unwrap().ends_with("/main.cpp"), "{summary:?}");
    // None of its claims is published: no file only it reads changes, and its
    // certified spelling is nowhere in the patch. The others' move publishes.
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(!patch.contains("--- h.h") && !patch.contains("--- main.cpp"), "{patch}");
    assert!(!patch.contains("::acme::Base"), "{patch}");
    assert!(patch.contains("+namespace acme {\n namespace tools {"), "{patch}");
    assert!(patch.contains("acme::tools::tool()"), "{patch}");
    let reader = Digest::from_hex(get_str(&frozen[0], "observer").unwrap()).unwrap();
    let last = rounds(&summary).len() as u64;
    assert!(last >= 2, "{summary:?}");
    let shipped = shard_claims(&root.join("store"), &summary, last, &reader);
    // The withheld reader refuses `h.h`'s opening in the shipped round, and its
    // session certifies `stay_h()`'s `Base` there.
    let refused = |c: &&Read| c.0.ends_with("/h.h") && c.3 == Stance::Refuse;
    assert!(shipped.iter().any(|c| refused(&c)), "{shipped:?}");
    let base = SHARED_H.find("{ Base b;").unwrap() as u64 + 2;
    let certificate = shipped.iter().find(|c| c.0.ends_with("/h.h") && c.1 == base);
    assert!(
        certificate.is_some_and(|c| c.3 == Stance::Replace && c.4 == "::acme::Base"),
        "{shipped:?}"
    );
    wp343_compile_image(
        "wp262-withheld-reader",
        &root.join("src"),
        &root.join("vfs.json"),
        &["main.cpp", "other.cpp"],
        &patch,
    );
}

// WP-252's keep-as-written verdict (`spec/migrate.md` §11.5, Kiln WP-5408) in
// a round with a refused opening. `legacy::c_var` is declared only in the
// read-only dependency, and its C-linkage definition is at global scope after
// `using namespace legacy::literals;`, which the plan retargets (`literals`
// moves whole). The retarget leaves the declarator no split projection and
// Kiln's in-place query no certified path, so only the plan's projection with
// its retarget answers: Kiln keeps the declarator as written (a rooted
// `int ::legacy::c_var` would drop the global binding `::c_var`). `memory.h`'s
// mixed `#if 1` envelope makes round 1 refuse its opening.
const C_DEP: &str = "#pragma once\nnamespace legacy {\nextern \"C\" { extern int c_var; }\n}\n";

const C_LINKAGE: &str = "#include \"memory.h\"
#include \"dep/dep.h\"
namespace legacy {
struct M {
  unsigned long long v;
};
namespace literals {
constexpr M operator\"\"_m(unsigned long long v) { return {v}; }
}
}
using namespace legacy::literals;
static_assert((5_m).v == 5);
inline int k() { return legacy::c_var; }
extern \"C\" { int c_var = 1; }
int main() { legacy::Tag t; (void)t; return k() - 1 + legacy::hold() - 7; }
";

/// The keep-as-written verdict answers in round 1 although `memory.h`'s
/// opening is refused there: round 1's own map keeps the C-linkage
/// definition as written instead of deferring it
/// (`declarator_placement_unknown`) until the opening is cured. The run
/// converges, the definition keeps its bytes, and the image compiles, runs
/// and verifies.
#[test]
fn wp262_c_linkage_keep_verdict_answers_in_a_round_with_a_refused_opening() {
    let root = test_root("wp262-keep-verdict");
    let (patch, report, summary) = super::split_moving_declarators::run_with_policy_and_verify_at(
        &root,
        "wp262-keep-verdict",
        &[("memory.h", MIXED), ("dep/dep.h", C_DEP), ("main.cpp", C_LINKAGE)],
        &["main.cpp"],
        "stay legacy::hold()\nstay legacy::later_hold()\n",
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"), "{summary:?}");
    let rounds = rounds(&summary);
    assert_eq!(rounds.len(), 2, "{summary:?}");
    // Round 1 refuses `memory.h`'s opening, and nothing defers.
    let refused = get_field(&rounds[0], "block_refusals").unwrap();
    assert_eq!(get_u64(refused, "stay_not_honoured"), Some(1), "{summary:?}");
    assert_eq!(get_u64(refused, "declarator_placement_unknown"), None, "{summary:?}");
    assert_eq!(get_u64(&rounds[0], "lookup_retries"), Some(0), "{summary:?}");
    let store = root.join("migrate-store");
    assert!(
        store_claims(&store, &summary, 1, "/memory.h").iter().any(|c| c.2 == Stance::Refuse),
        "round 1 refuses the opening"
    );
    // Round 1's own claim at the definition's `c_var`: kept as written.
    let lo = C_LINKAGE.find("int c_var = 1").unwrap() as u64 + 4;
    let site: Vec<_> = store_claims(&store, &summary, 1, "/main.cpp")
        .into_iter()
        .filter(|c| c.0 == lo && c.1 == lo + 5)
        .map(|c| (c.2, c.3))
        .collect();
    assert_eq!(site, [(Stance::Keep, String::new())], "round 1 keeps the definition");
    assert!(patch.contains("+using namespace acme::literals;"), "{patch}");
    assert!(patch.contains("\n extern \"C\" { int c_var = 1; }\n"), "{patch}");
    assert!(!patch.contains("::c_var = 1"), "{patch}");
    wp343_verified("wp262-keep-verdict", &report, &patch);
}
