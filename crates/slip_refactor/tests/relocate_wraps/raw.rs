//! Unique source inputs from the published WP-194 review-a through review-e probes.

use slip_model::migrate::MigrateRule;

use crate::wraps_driver::{Variant, f, f_if, observe, observe_with, rule};

#[path = "raw_a.rs"]
mod raw_a;
#[path = "raw_b.rs"]
mod raw_b;
#[path = "raw_c.rs"]
mod raw_c;
#[path = "raw_d.rs"]
mod raw_d;
#[path = "raw_e.rs"]
mod raw_e;
#[path = "raw_policy.rs"]
mod raw_policy;

type RuleNames = (&'static str, &'static str);

fn pin(variant: &Variant<'_>, names: Option<RuleNames>) {
    let observed = if let Some((from, to)) = names {
        observe_with(variant, &MigrateRule::parse(from, to).unwrap(), None)
    } else {
        observe(variant)
    };
    assert_pin(variant, &observed);
}

fn pin_with_check(variant: &Variant<'_>, extra: &str) {
    assert_pin(variant, &observe_with(variant, &rule(), Some(extra)));
}

fn assert_pin(variant: &Variant<'_>, observed: &str) {
    let mut expected = include_str!("raw.tsv").lines().filter(|line| {
        let mut fields = line.split('\t');
        fields.next() == Some(variant.class) && fields.next() == Some(variant.name)
    });
    assert_eq!(expected.next(), Some(observed), "{}", variant.name);
    assert_eq!(expected.next(), None, "duplicate pin for {}", variant.name);
}
