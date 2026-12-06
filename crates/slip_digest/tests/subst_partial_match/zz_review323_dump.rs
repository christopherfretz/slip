//! Review-323: the Kiln tables of the flipped fixtures, printed at this pin.
use super::review_cases::{proof_image, proof_rename_rule};
use super::*;

fn dump(name: &str, source: &str) {
    let imgs = [
        ("pre", proof_image(source, "PRE_IMAGE", &RuleTable::empty())),
        ("wrong", proof_image(source, "B", &proof_rename_rule())),
        ("control", proof_image(source, "n=m", &relocate_rule())),
    ];
    for (label, (out, t)) in &imgs {
        eprintln!(
            "ZZDUMP {name} {label}: partial_keys={} keyed_rows={} unaccounted={:?} keys={:?} causes={:?}",
            t.partial_keys, t.keyed_rows, t.unaccounted, t.keys, substitution_causes(out)
        );
        eprintln!("ZZDUMP {name} {label} streams: {:?}", t.streams);
    }
    let w = compare(&imgs[0].1.0, &imgs[1].1.0);
    let c = compare(&imgs[0].1.0, &imgs[2].1.0);
    eprintln!("ZZDUMP {name} wrong-verdict: {w:?}");
    eprintln!("ZZDUMP {name} control-verdict: {c:?}");
}

macro_rules! src {
    ($n:literal) => {
        include_str!(concat!("../../../../docs/design/notes/267r-cxx/", $n, ".cpp"))
    };
}

#[test]
fn zz323_dump_flips() {
    dump("using_decl_dependent_base", src!("using_decl_dependent_base"));
    dump("dependent_base", src!("r2/dependent_base"));
    dump("dependent_base_template_member", src!("r2/dependent_base_template_member"));
    dump("member_alias_dependent_outer", src!("r2/member_alias_dependent_outer"));
    dump("r_ttp_default_in_qualifier", src!("r_ttp_default_in_qualifier"));
}

