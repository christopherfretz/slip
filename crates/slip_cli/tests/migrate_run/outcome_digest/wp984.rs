//! WP-984, `spec/landed/migrate/WP-984.md`: with `--outcome-digest only` the front end's
//! outcome digest is the judge of a move.
use super::*;

/// The alias names the symbol of a function that moves, as text.
const ALIAS: &str = "namespace acme { inline int there() { return 0; } }
namespace legacy {
int h() { return 5; }
int __attribute__((alias(\"_ZN6legacy1hEv\"))) ag();
}
int main() { return legacy::ag() - 5 + acme::there(); }\n";

#[test]
fn wp984_probe() {
    let by = |_: &Path| clang().path.display().to_string();
    let case = program("wp984-alias", ALIAS);
    for how in [&ONLY[..], &FIRST, &["--outcome-digest", "off"], &[ONLY[0], ONLY[1], CROSS]] {
        let ended = run_by("alias", &case, by, how);
        eprintln!("== {how:?} code {}\n{}\n{}\n{:?}", ended.code, ended.out, ended.ran.patch, ended.conflicts);
    }
}
