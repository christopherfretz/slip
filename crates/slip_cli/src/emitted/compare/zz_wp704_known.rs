//! Probe: all symbols that a reader is refused for, also those with a row.

use super::*;

#[test]
fn zz_wp863_a_symbol_with_a_row_beside_one_without_is_listed() {
    let map = map(&["legacy::f()", "legacy::g()"], &[]);
    let user = |f: &str, uses: &[&str]| {
        let calls: Vec<_> = uses.iter().map(|q| format!("call\t{q}")).collect();
        function(f, &calls.iter().map(String::as_str).collect::<Vec<_>>())
    };
    let source = user("_ZN6legacy1fEv", &["_ZN6legacy1gEv", "_ZN6legacy1rEv"]);
    let image = user("_ZN4acme1fEv", &["_ZN4acme1qEv", "_ZN4acme1rEv"]);
    let found = said(&source, &image, &map);
    let Verdict::NoAnswer { nameless, .. } = found.verdict else { panic!("{found:?}") };
    let listed: Vec<&str> = nameless.keys().map(String::as_str).collect();
    assert!(listed.contains(&"_ZN6legacy1gEv"), "{listed:?}");
}
