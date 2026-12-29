use slip_model::outcome_digest::UnitVerdict;

use super::*;

/// A panic of the front end is no verdict, and no end of the run either.
#[test]
fn wp953_a_panic_is_a_reason() {
    let text = "a made panic".to_owned();
    let of = |ask: fn(String) -> u32| caught(|| ask(text.clone())).unwrap_err();
    assert_eq!(of(|text| panic!("{text}")), "panicked: a made panic");
    assert_eq!(of(|_| panic!("a literal")), "panicked: a literal");
    assert_eq!(caught(|| 7), Ok(7));
    let why = of_side("source", of(|_| panic!("a literal")));
    let said = OutcomeDigest::unknown(&why);
    assert_eq!((said.unit, &*said.reason), (UnitVerdict::Unknown, "panicked: a literal"));
    assert_eq!(of_side("source", "no map shard".to_owned()), "source: no map shard");
}
