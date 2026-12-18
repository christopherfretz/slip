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

/// Every claim in round `round`'s own map shards on the file ending in
/// `suffix`: its range, stance and replacement text.
fn round_claims(
    root: &Path,
    summary: &Value,
    round: u64,
    suffix: &str,
) -> Vec<(u64, u64, Stance, String)> {
    let plan = Digest::from_hex(get_str(summary, "plan").unwrap()).unwrap();
    let basis =
        BasisRoot::from_bytes(&fs::read(root.join("store").join("basis.1")).unwrap()).unwrap();
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let mut out = Vec::new();
    for observer in basis.observers {
        let bytes = store.read_shard(&plan, Phase::Map, round, &observer).unwrap().unwrap();
        let edits = Shard::from_bytes(&bytes).unwrap().edits.unwrap();
        for claim in &edits.claims {
            let file = &edits.files[usize::try_from(claim.file).unwrap()];
            if file.path.ends_with(suffix.as_bytes()) {
                out.push((claim.lo, claim.hi, claim.stance, text(&claim.pieces)));
            }
        }
    }
    out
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
