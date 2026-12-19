//! Review probe (slip PR 302, round 1): the coordinator's attack on the
//! stringized-literal rule. Verify keeps rejecting a literal change that is
//! not provably the stringization of an edited argument.

use super::*;

/// A plain literal that merely contains the edited text, beside an ASSERT
/// whose stringized argument is edited: the plain literal's change is
/// `changed`.
#[test]
fn zz_review272_literal_containing_the_text() {
    let src = "\
namespace legacy { int f(); }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(#x))
void check() {
    ASSERT(legacy::f() == 0);
    fail(\"legacy::f() == 0\");
}
";
    let shard = run_apply_pair(
        "zz-272-contains-text",
        src,
        &["legacy::f()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("legacy::f", 0, spelled(0, "acme::f")),
            ("legacy::f", 1, lit("acme::f")),
        ],
    );
    assert_mismatch_changed("zz-272-contains-text", &shard);
}

/// `#x` reached through two macro levels where the outer level stringizes a
/// macro NAME (not the edited argument): the literal is the expansion of a
/// macro body that is never edited, so the change is `changed`.
#[test]
fn zz_review272_two_levels_unedited_body() {
    let src = "\
namespace legacy { int f(); }
void fail(const char*);
#define STR2(x) #x
#define STR(x) STR2(x)
#define NAME legacy_f
#define CHECK(x) ((x) ? (void)0 : fail(STR(NAME)))
void check() {
    CHECK(legacy::f() == 0);
}
";
    let shard = run_apply_pair(
        "zz-272-two-levels",
        src,
        &["legacy::f()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("legacy::f", 0, spelled(0, "acme::f")),
            ("NAME legacy_f", 0, lit("NAME acme_f")),
        ],
    );
    assert_mismatch_changed("zz-272-two-levels", &shard);
}

/// A concatenated literal whose literal piece repeats the edited text: the
/// stringized piece is provable, the literal piece's change is not.
#[test]
fn zz_review272_concatenated_literal_piece() {
    let src = "\
namespace legacy { int f(); }
void fail(const char*);
#define ASSERT(x) ((x) ? (void)0 : fail(\"legacy::f: \" #x))
void check() {
    ASSERT(legacy::f() == 0);
}
";
    let shard = run_apply_pair(
        "zz-272-concat",
        src,
        &["legacy::f()"],
        vec![
            ("namespace legacy", 0, lit("namespace acme")),
            ("\"legacy::f: \"", 0, lit("\"acme::f: \"")),
            ("legacy::f", 1, spelled(0, "acme::f")),
        ],
    );
    assert_mismatch_changed("zz-272-concat", &shard);
}
