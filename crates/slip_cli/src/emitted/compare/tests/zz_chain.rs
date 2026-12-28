//! Probe (fails): a local function that stands before its caller is met with the
//! caller and by what it holds; which slot is kept follows the order of the lines.
use super::*;

#[test]
fn wp892_a_local_function_before_its_caller_has_the_slot_of_the_caller() {
    let program = |space: &str, [a, b]: [&str; 2]| {
        let local = |name: &str, body: &[String]| {
            let symbol = format!("_ZN{space}L1{name}Ev");
            let body = body.iter().map(|l| format!("\t{l}\n")).collect::<Vec<_>>().concat();
            format!("\t.text\n{symbol}:\n{body}\tret\n")
        };
        let call = |name: &str| format!("call\t_ZN{space}L1{name}Ev");
        literal(".LC0", a)
            + &literal(".LC1", b)
            + &local("m", &["leaq\t.LC0(%rip), %rdi".to_owned()])
            + &local("n", &["leaq\t.LC1(%rip), %rdi".to_owned()])
            + &local("l", &[call("m")])
            + &local("k", &["nop".to_owned(), call("n")])
    };
    let source = program("6legacy", ["a1", "b1"]);
    let found = said(&source, &program("4acme", ["z1", "a2"]), &map(&[], &[]));
    let texts: Vec<_> = slots(&found).into_iter().map(|[_, _, a, b]| [a, b]).collect();
    assert_eq!(texts, [["a1", "z1"], ["b1", "a2"]]);
}

/// Passes at the head: no two slots have one place in the source. A comparison that
/// keeps one slot for each place in the image gives both slots the place of `n`.
#[test]
fn wp892_no_two_slots_have_one_place_in_the_source() {
    let program = |space: &str, [a, b]: [&str; 2]| {
        let local = |name: &str, body: &[String]| {
            let symbol = format!("_ZN{space}L1{name}Ev");
            let body = body.iter().map(|l| format!("\t{l}\n")).collect::<Vec<_>>().concat();
            format!("\t.text\n{symbol}:\n{body}\tret\n")
        };
        let call = |name: &str| format!("call\t_ZN{space}L1{name}Ev");
        literal(".LC0", a)
            + &literal(".LC1", b)
            + &local("m", &["leaq\t.LC0(%rip), %rdi".to_owned()])
            + &local("n", &["leaq\t.LC1(%rip), %rdi".to_owned()])
            + &local("l", &[call("m")])
            + &local("k", &["nop".to_owned(), call("n")])
    };
    let source = program("6legacy", ["a1", "b1"]);
    let found = said(&source, &program("4acme", ["z1", "a2"]), &map(&[], &[]));
    let places: Vec<_> = slots(&found).into_iter().map(|[place, ..]| place).collect();
    assert_eq!(places, ["_ZN6legacyL1mEv#0:0:0", "_ZN6legacyL1nEv#0:0:0"]);
}
