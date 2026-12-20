//! Review probe (WP-477 round 2): a new pending row whose single applied span
//! carries two different moving subjects must stay unattributed (entity None,
//! so the run stops unattributed_ownership), never charged to the first subject.
use super::issues::{Issue, Source};
use super::publication::tests::{golden_set, image};
use super::{Digest, FoldOutput};

fn fold_with_movers(movers: &[Digest]) -> FoldOutput {
    use slip_model::migrate::MigrateRule;
    use slip_model::transform::Ownership;
    use slip_reduce::fold::{Derived, FoldOptions, NoFiles, Wraps, fold};
    use std::collections::BTreeMap;
    struct Empty;
    impl slip_reduce::Shards for Empty {
        fn len(&self) -> usize {
            0
        }
        fn observer(&self, _: usize) -> Digest {
            unreachable!()
        }
        fn open(&self, _: usize) -> Result<Option<Vec<u8>>, String> {
            unreachable!()
        }
    }
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let files = Ownership { owned: vec![b"/src".to_vec()], readonly: vec![], rebuilt: vec![] };
    let mut options = FoldOptions::new(rule, files, Wraps::Wired, Derived::Unwired);
    let mut out = fold(&Empty, &BTreeMap::new(), &NoFiles, &mut options).unwrap();
    out.mover_units = movers.to_vec();
    out.mover_units.sort_unstable();
    out
}

#[test]
fn zz_wp477_pending_span_with_two_movers_is_unattributed() {
    let mut set = golden_set();
    let overlay = image(&set);
    let span = &overlay.files[0].spans[0];
    let (lo, hi) = (span.post_lo, span.post_hi);
    let [one, two] = [1, 2].map(|n| Digest([n; 32]));
    let fold = fold_with_movers(&[one, two]);
    let mut attribute = |subjects: &[Digest]| {
        set.edits[0].subjects = subjects.to_vec();
        let mut issue =
            Issue::new("ownership_pending", Source::Pending { file: 0, lo, hi }, vec![]);
        issue.attribute(&fold, &overlay, &set);
        issue.entity
    };
    assert_eq!(attribute(&[one]), Some(one));
    assert_eq!(attribute(&[one, two]), None, "two movers at one new pending span");
}
