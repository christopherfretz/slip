//! Probe (fails): two constants get two slots each, with different texts.
use super::*;

#[test]
fn wp892_a_source_place_has_one_slot() {
    let text = |space: &str, a: &str, b: &str| {
        format!(
            "namespace {space} {{ void b() {{
  static const char *s __attribute__((section(\"mine2\"), used)) = \"{a}\";
  static const char *u __attribute__((section(\"mine2\"), used)) = \"{b}\";
}} }}
"
        )
    };
    let programs = [&text("legacy", "a1", "b1")[..], &text("acme", "z1", "a2")];
    for compiler in COMPILERS {
        let texts = emitted("one-slot", compiler, &["-std=c++20", "-O0"], &programs);
        let found = compared(&texts[0], &texts[1], &[("_ZN6legacy1bEv", "_ZN4acme1bEv")]);
        let slots = found.slots.iter().map(|s| (s.before.as_str(), s.after.as_str()));
        let mut slots: Vec<_> = slots.collect();
        slots.sort_unstable();
        assert_eq!(slots, [("a1", "z1"), ("b1", "a2")], "{compiler}");
    }
}
