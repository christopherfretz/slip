//! Review probes for the withhold fix (not for landing as is).

use super::*;

fn site(path: &[u8]) -> Site {
    Site { file: FileRef { path: path.to_vec(), size: 8, content: Digest([3; 32]) }, lo: 1, hi: 2 }
}

fn refuse_offer(site: &Site, key: Digest) -> Offer {
    Offer {
        site: site.clone(),
        original: Stance::Refuse,
        start: JudgeRung::Rooted,
        candidates: vec![Candidate {
            rung: JudgeRung::Rooted,
            action: JudgeAction::Replace(b"::to::x".to_vec()),
            expected: ExpectedBinding {
                key,
                requirement: Requirement::Role(slip_digest::spelling::Role::Expr),
            },
            certified: true,
        }],
    }
}

fn ordinary() -> EditSet {
    EditSet::from_json(
        &slip_model::json::parse(include_bytes!(
            "../../../../slip_model/tests/golden/editset.json"
        ))
        .unwrap(),
    )
    .unwrap()
}

/// The PR's stated verdict change: a frozen reader that reads the header
/// but made NO offer at the site used to keep the site from joining
/// (`choose` needs every reader's offer). Withheld, the live reader joins
/// it alone. Verify is then the only thing that keeps the frozen reader's
/// view of the site in play.
#[test]
fn zz_frozen_reader_without_offer_no_longer_blocks_the_join() {
    let (frozen, live) = (Digest([1; 32]), Digest([2; 32]));
    let shared = site(b"/src/header.h");
    let mut offers = Offers::default();
    for observer in [frozen, live] {
        offers.readers.entry(shared.file.path.clone()).or_default().insert(observer);
        offers.shards.insert(observer, Digest([observer.0[0] + 10; 32]));
    }
    offers.by_site.entry(shared.clone()).or_default().insert(live, refuse_offer(&shared, live));
    let observed = BTreeSet::from([frozen, live]);
    let ordinary = ordinary();
    let (choices, offered) = offers.choices(&observed, &ordinary);
    assert!(choices.is_empty());
    assert_eq!(offered, 1);
    offers.withhold(&BTreeSet::from([frozen]));
    let (choices, offered) = offers.choices(&observed, &ordinary);
    assert_eq!(offered, 1);
    let alts = offers.alternatives(&choices);
    assert_eq!(alts.keys().copied().collect::<Vec<_>>(), [live]);
}

/// A site whose only offers came from the frozen reader, in a file a live
/// reader also reads: after withhold it has an empty offer map. It must not
/// join, must not name the frozen shard, and must not panic.
#[test]
fn zz_site_offered_only_by_frozen_reader_in_shared_file_is_not_joined() {
    let (frozen, live) = (Digest([1; 32]), Digest([2; 32]));
    let shared = site(b"/src/header.h");
    let mut offers = Offers::default();
    for observer in [frozen, live] {
        offers.readers.entry(shared.file.path.clone()).or_default().insert(observer);
        offers.shards.insert(observer, Digest([observer.0[0] + 10; 32]));
    }
    offers.by_site.entry(shared.clone()).or_default().insert(frozen, refuse_offer(&shared, frozen));
    let observed = BTreeSet::from([frozen, live]);
    let ordinary = ordinary();
    offers.withhold(&BTreeSet::from([frozen]));
    let (choices, offered) = offers.choices(&observed, &ordinary);
    assert!(choices.is_empty());
    assert_eq!(offered, 0);
    assert!(offers.alternatives(&choices).is_empty());
}
