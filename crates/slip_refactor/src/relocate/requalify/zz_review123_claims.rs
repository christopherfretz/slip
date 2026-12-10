//! Review probes (round 2): the two refusal unions this round moved onto
//! `Pins::union`, every field.

use super::*;

fn key(s: &str) -> (Digest, String) {
    (slip_model::hash::content_digest(s.as_bytes()), s.to_owned())
}

fn refuse(unit: u32, name: Symbol, mover: &str, non_unit: u32) -> Stance {
    Stance::Refuse {
        reason: Reason::UsesDisagree,
        pins: Pins {
            units: vec![DeclId::new(unit)],
            names: vec![name],
            paired_movers: vec![key(mover)],
            non_units: vec![DeclId::new(non_unit)],
        },
    }
}

fn with_anchor(f: impl FnOnce(WrittenRefId, FileId)) {
    use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};
    let snippet = Snippet {
        files: &[("m.cpp", "namespace n { int v; } int w = n::v;\n")],
        main: "m.cpp",
        include: &[],
        std: "c++17",
    };
    parse_with_tables(&snippet, &Extra::default(), |parsed| {
        let (anchor, _) = parsed.ast.written_refs.iter().next().expect("a written ref");
        f(anchor, parsed.main_file);
    })
    .expect("parses");
}

fn assert_all(pins: &Pins, a: Symbol, b: Symbol) {
    assert_eq!(pins.units, [DeclId::new(1), DeclId::new(2)]);
    assert_eq!(pins.names, [a, b]);
    assert_eq!(pins.paired_movers, [key("a"), key("b")]);
    assert_eq!(pins.non_units, [DeclId::new(3), DeclId::new(4)]);
}

/// `merge`'s refuse+refuse arm keeps every field, names and paired movers
/// included (the PR's test asserts `units` and `non_units` only).
#[test]
fn zz_r123_merge_refuse_refuse_every_field() {
    let (a, b) = (Symbol::from_index(1), Symbol::from_index(2));
    with_anchor(|anchor, file| {
        let at = At { file, lo: 0, hi: 1, tier: 0, macro_site: None };
        let mut prev = Claim::one(anchor, at.clone(), refuse(1, a, "a", 3), false);
        merge(&mut prev, Claim::one(anchor, at, refuse(2, b, "b", 4), false)).expect("merges");
        let Stance::Refuse { pins, .. } = prev.stance else { panic!("still a refusal") };
        assert_all(&pins, a, b);
    });
}

/// `combine_landings`' refusal loop (`Refused { through: false }`) keeps every
/// field of every refusing landing: no test reaches it with `non_units`.
#[test]
fn zz_r123_combine_landings_refusals_every_field() {
    let (a, b) = (Symbol::from_index(1), Symbol::from_index(2));
    with_anchor(|anchor, file| {
        let landing = |tier: u64, want: Stance| Landing {
            anchor,
            at: At { file, lo: 0, hi: 1, tier, macro_site: None },
            want: Want::Claim(want),
            rooted: None,
            pins: Pins::default(),
            notes: BTreeSet::new(),
            guard: None,
        };
        let landings = [landing(0b10, refuse(1, a, "a", 3)), landing(0b10, refuse(2, b, "b", 4))];
        let mut counters = BTreeMap::new();
        let c = combine_landings(&landings, &mut counters).expect("combines").expect("a claim");
        let Stance::Refuse { pins, .. } = c.stance else { panic!("a refusal") };
        assert_all(&pins, a, b);
    });
}
