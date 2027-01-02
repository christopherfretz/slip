//! WP-1144, `spec/landed/migrate/WP-984.md` §1: an `asm` statement that the move shifts. No
//! edit of a move adds or removes a line, so here the statement shifts in its line, behind a
//! name that is written with fewer letters. Two texts with the statement on another line are in
//! the tests of `outcome.rs` in `slip_refactor`.
use super::*;

/// A function that moves, with the statement `asm` behind a name that the move rewrites.
fn behind_a_name(asm: &str) -> String {
    format!(
        "namespace legacy {{ struct Date {{ int d = 0; }};
inline int idle() {{ legacy::Date date; {asm}; return date.d; }} }}
int main() {{ return legacy::idle(); }}\n"
    )
}

/// The statement is equal wherever it is. The image is published by the digest alone.
#[test]
fn wp1144_an_asm_statement_that_a_move_shifts_is_published() {
    let main = behind_a_name("__asm__ __volatile__(\"nop\")");
    let case = program("wp1144-nop", &main);
    let ended = without_a_compiler("wp1144-nop", &case, &ONLY);
    ended.published();
    assert_eq!(ended.table("accepted", "equal"), 1, "{}", ended.out);
    assert_eq!(ended.image("m.cpp"), main.replace("legacy", "acme"));
}

/// The operand is the column of the statement, which is another one in the image. The program
/// is another one too, so nothing is published.
#[test]
fn wp1144_an_operand_that_is_its_column_is_still_refused() {
    let main = behind_a_name("__asm__ __volatile__(\"\" : : \"i\"(__builtin_COLUMN()))");
    let case = program("wp1144-column", &main);
    let ended = without_a_compiler("wp1144-column", &case, &ONLY);
    let item = ended.refused();
    assert_eq!(what(item), ["proof", "digest_different"], "{item:?}");
    let message = get_str(item, "message").unwrap();
    assert!(message.contains("equal in core but for position"), "{message}");
    assert_eq!(ended.table("accepted", "equal_in_core"), 1, "{}", ended.out);
}
