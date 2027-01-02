//! WP-1050 (`docs/wp/WP-1050.md`): with no reader to compile, the comparison reads no
//! text of the image. The overlay's texts are not in the fresh store, so a step
//! that reads one fails.

use std::collections::{BTreeMap, BTreeSet};

use slip_exec::process::Limits;
use slip_model::Digest;
use slip_model::json;
use slip_model::overlay::Overlay;

// By `super`: two test binaries have this module below another root.
use super::super::emitted::{Compilers, Judge};
use super::{judge, judge_sites, publication, second};

#[test]
fn wp1050_no_text_of_the_image_is_read_without_a_compiler() {
    let overlay = Overlay::from_json(
        &json::parse(include_bytes!("../../../slip_model/tests/golden/overlay.json")).unwrap(),
    )
    .unwrap();
    assert!(overlay.files.iter().any(|f| f.pre != f.post));
    let [reader, left] = [1, 4].map(|n| Digest([n; 32]));
    let (_, report, _) = judge_sites::tests::stale_reader(reader, left);
    judge::tests::with_basis("wp1050-no-text", |basis| {
        let dir = crate::case_scratch::Scratch::in_test_root_or_temp("wp1050-judge").unwrap();
        let judge = Judge::new(
            dir.as_ref().join("run"),
            &[],
            &Compilers::default(),
            slip_exec::jobserver::Pool::none(),
            Limits::default(),
            0,
            &mut |_| {},
        )
        .unwrap();
        let how = (false, second::Use::default(), None);
        let second = second::Second::new(
            judge,
            &slip_model::transform::Ownership { owned: vec![b"/s".to_vec()], readonly: vec![] },
            second::Entities::default(),
            BTreeSet::new(),
            how,
        );
        let mut verdict = publication::Verdict::default();
        let answer = second.compare(
            &mut second::Images::default(),
            basis,
            (Digest([9; 32]), &overlay, &BTreeSet::new()),
            &BTreeMap::new(),
            1,
            (&report, [&BTreeSet::new(); 2], &mut verdict),
        );
        assert!(answer.is_ok(), "{}", answer.err().map_or(String::new(), |e| format!("{e:?}")));
    });
}
