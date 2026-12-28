//! Probes (fail): a slot at a place whose text stays. The objects are paired by what
//! they hold and by their positions; where the position shows no change, the slot of
//! the other pairing is kept.
use super::*;

fn statics(space: &str, a: &str, b: &str) -> String {
    format!(
        "namespace {space} {{ void b() {{
  static const char *s __attribute__((section(\"mine2\"), used)) = \"{a}\";
  static const char *u __attribute__((section(\"mine2\"), used)) = \"{b}\";
}} }}
"
    )
}

fn pairs_of(name: &str, programs: [&str; 2], level: &str, compiler: &str) -> Vec<(String, String)> {
    let texts = emitted(name, compiler, &["-std=c++20", level], &programs);
    let found = compared(&texts[0], &texts[1], &[("_ZN6legacy1bEv", "_ZN4acme1bEv")]);
    assert!(matches!(found.verdict, Verdict::Strings { .. }), "{:?}", found.verdict);
    found.slots.iter().map(|s| (s.before.clone(), s.after.clone())).collect()
}

fn pair(a: &str, b: &str) -> (String, String) {
    (a.to_owned(), b.to_owned())
}

/// One text changes; the comparison has one slot.
#[test]
fn wp892_a_source_place_whose_text_stays_has_no_slot() {
    let programs = [&statics("legacy", "a1", "b1")[..], &statics("acme", "a1", "a0")];
    let found = COMPILERS.map(|c| pairs_of("zz-stays", programs, "-O0", c));
    assert_eq!(found, COMPILERS.map(|_| vec![pair("b1", "a0")]));
}

/// The same where the first text changes: a comparison that keeps one slot for each
/// place in the image, and not in the source, has two slots for the first place.
#[test]
fn wp892_one_slot_for_a_source_place_beside_a_text_that_stays() {
    let programs = [&statics("legacy", "a1", "b1")[..], &statics("acme", "z1", "b1")];
    let found = COMPILERS.map(|c| pairs_of("zz-beside", programs, "-O0", c));
    assert_eq!(found, COMPILERS.map(|_| vec![pair("a1", "z1")]));
}

/// Two constants in each object: one changes, the comparison has one slot.
#[test]
fn wp892_one_changed_constant_of_two_arrays_is_one_slot() {
    let text = |space: &str, a: &str| {
        format!(
            "namespace {space} {{ void b() {{
  static const char *s[] __attribute__((section(\"mine2\"), used)) = {{\"a1\", \"a2\"}};
  static const char *u[] __attribute__((section(\"mine2\"), used)) = {{\"{a}\", \"b2\"}};
}} }}
"
        )
    };
    let programs = [&text("legacy", "b1")[..], &text("acme", "a0")];
    let found = COMPILERS.map(|c| pairs_of("zz-arrays", programs, "-O0", c));
    assert_eq!(found, COMPILERS.map(|_| vec![pair("b1", "a0")]));
}
