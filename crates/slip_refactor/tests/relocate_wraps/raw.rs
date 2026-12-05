//! Unique source inputs from the published WP-194 review-a through review-e probes.

use slip_model::migrate::MigrateRule;

use crate::wraps_driver::{Variant, f, f_if, observe, observe_with, rule};

#[path = "raw_a.rs"]
mod raw_a;
#[path = "raw_b.rs"]
mod raw_b;
#[path = "raw_binding.rs"]
mod raw_binding;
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
    assert_pin(variant, &observe_variant(variant, names));
}

fn observe_variant(variant: &Variant<'_>, names: Option<RuleNames>) -> String {
    if let Some((from, to)) = names {
        observe_with(variant, &MigrateRule::parse(from, to).unwrap(), None)
    } else {
        observe(variant)
    }
}

fn pin_with_bound(variant: &Variant<'_>, names: Option<RuleNames>, policy: &str) {
    pin(variant, names);
    let name = format!("{}-bound", variant.name);
    let bound = Variant { name: &name, policy, ..*variant };
    let observed = observe_variant(&bound, names);
    assert!(
        // From WP-300 a twin can also wrap (`e6x`): planned, and pinned row by row.
        matches!(observed.split('\t').nth(2), Some("rename-owner" | "refuse-cure" | "wrap")),
        "{name}: the spelling twin must reach planning, got {observed}"
    );
    assert_pin(&bound, &observed);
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
