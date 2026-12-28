//! Probe (passes): a definition without a constant counts as a part.
use super::*;

#[test]
fn wp892_a_definition_without_a_constant_counts_as_a_part() {
    let program = |f: &str, text: &str| {
        let block = |header: &str, body: &str| format!("\t.section\t{header}\n\t.long\t1\n{body}");
        block(".info,  \"a\",@progbits", "")
            + &function(f, &["ret"])
            + &block(".info, \"a\",@progbits", &format!("\t.string\t\"{text}\"\n"))
    };
    let map = map(&["legacy::f()"], &[]);
    let source = program("_ZN6legacy1fEv", "b");
    let found = slots(&said(&source, &program("_ZN4acme1fEv", "v"), &map));
    let places: Vec<_> = found.iter().map(|[at, ..]| &**at).collect();
    assert_eq!(places, ["(no label) .info, \"a\",@progbits#1:1:0"]);
}
