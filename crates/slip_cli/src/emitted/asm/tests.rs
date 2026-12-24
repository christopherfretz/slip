//! `spec/landed/migrate/WP-713.md` §3.

use super::*;

fn read(text: &str) -> Emitted {
    emitted(text, &Names::new())
}

fn same(a: &str, b: &str) -> bool {
    let (a, b) = (read(a), read(b));
    format!("{:?}{:?}{:?}", a.entities, a.start_up, a.attributes)
        == format!("{:?}{:?}{:?}", b.entities, b.start_up, b.attributes)
}

fn function(line: &str) -> String {
    format!("\t.text\n\t.globl\tf\nf:\n{line}\n\tret\n")
}

/// The list is closed: whoever adds to it changes the specification too.
#[test]
fn wp713_the_directives_left_out_are_these() {
    assert_eq!(LEFT_OUT, [".file", ".ident", ".size", ".addrsig", ".loc"]);
    let plain = function("\tnop");
    for line in ["\t.file\t\"b.cpp\"", "\t.ident\t\"X\"", "\t.size\tf, .-f", "\t.addrsig"] {
        assert!(same(&plain, &function(&format!("\tnop\n{line}"))), "{line}");
    }
    assert!(same(&plain, &function("\tnop\n\t.loc\t1 2 3")));
}

/// A directive nothing is known of is compared like an instruction.
#[test]
fn wp713_an_unknown_directive_is_a_difference() {
    let plain = function("\tnop");
    for line in ["\t.variant_pcs\tf", "\t.brand_new\t1", "\t.cfi_signal_frame"] {
        assert!(!same(&plain, &function(&format!("\tnop\n{line}"))), "{line}");
    }
}

/// How a function is aligned counts, and padding inside it does not.
#[test]
fn wp713_a_function_keeps_its_alignment() {
    let plain = function("\tnop");
    assert!(same(&plain, &function("\tnop\n\t.p2align\t4,,10")));
    let aligned = |n: u8| plain.replace("\t.globl", &format!("\t.p2align\t{n}\n\t.globl"));
    assert!(same(&aligned(4), &aligned(4)));
    assert!(!same(&aligned(4), &aligned(5)));
}

/// A label of the compiler is what it stands for, and one that nothing
/// defines is reported.
#[test]
fn wp713_a_label_of_the_compiler_is_compared_by_what_it_stands_for() {
    let text = |label: &str, value: u8| {
        format!(
            "\t.section\t.rodata\n{label}:\n\t.long\t{value}\n\
             \t.text\n\t.globl\tf\nf:\n\tleaq\t{label}(%rip), %rax\n\tret\n"
        )
    };
    assert!(same(&text(".LC0", 1), &text(".LC4", 1)));
    assert!(!same(&text(".LC0", 1), &text(".LC0", 2)));
    let lost = read(&function("\tleaq\t.LC9(%rip), %rax"));
    assert_eq!(lost.lost.len(), 1, "{:?}", lost.lost);
}

/// Two constructors of one class, and two locals of one name, stay apart.
#[test]
fn wp713_symbols_that_a_demangler_reads_the_same_keep_apart() {
    let text = "\t.globl\t_ZN1SC1Ev\n_ZN1SC1Ev:\n\tret\n\t.globl\t_ZN1SC2Ev\n_ZN1SC2Ev:\n\tret\n";
    let read = |names: &[&str]| Ok(names.iter().map(|_| "S::S()".to_owned()).collect());
    let names = Demangled::of(text, read).unwrap().0;
    assert_eq!(names.len(), 2);
    assert_ne!(names["_ZN1SC1Ev"], names["_ZN1SC2Ev"]);
    let two = "_Zx:\n_Zxy:\n";
    let read = |names: &[&str]| Ok(names.iter().map(|_| "f()::v".to_owned()).collect());
    let names = Demangled::of(two, read).unwrap().0;
    assert_eq!(names["_Zx"], "f()::v{1 of 2}");
    assert_eq!(unnumbered(&names["_Zxy"]), "f()::v");
}

/// A demangler that leaves a line out is an error, not another name.
#[test]
fn wp713_a_short_answer_of_the_demangler_is_an_error() {
    let read = |_: &[&str]| Ok(Vec::new());
    assert!(Demangled::of("_Zx:\n", read).is_err());
}
