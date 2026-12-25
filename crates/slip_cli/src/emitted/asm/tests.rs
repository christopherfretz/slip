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
    // clang writes `.globl` on both machines and g++ on x86-64. g++ writes
    // `.global` on AArch64.
    for shown in [".globl", ".global"] {
        let align = |n: u8| format!("\t.p2align\t{n}\n\t{shown}");
        let aligned = |n: u8| plain.replace("\t.globl", &align(n));
        assert!(same(&aligned(4), &aligned(4)));
        assert!(!same(&aligned(4), &aligned(5)));
    }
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

/// g++ writes the flags of a section the first time only. The same constant
/// comes first in one text and later in another, as it does when the string
/// beside it goes to another pool.
#[test]
fn wp713_a_section_has_the_flags_of_its_first_mention() {
    let code =
        "\t.text\n\t.globl\tf\nf:\n\tleaq\t.LA(%rip), %rdi\n\tleaq\t.LB(%rip), %rsi\n\tret\n";
    let text = |a: &str, b: &str, last: &str| {
        format!("{a}\n.LA:\n\t.string\t\"one\"\n{b}\n.LB:\n\t.string\t\"two\"\n{last}\n{code}")
    };
    let full = "\t.section\t.rodata.str1.1,\"aMS\",@progbits,1";
    let short = "\t.section\t.rodata.str1.1";
    let other = "\t.section\t.rodata.str1.8,\"aMS\",@progbits,1";
    let plain = text(full, "", "");
    for (a, b) in [(full, short), (other, full), (full, other)] {
        assert!(same(&plain, &text(a, b, "")), "{a} {b}");
    }
    // The other of the two comes first.
    let swapped = |a: &str, b: &str| {
        format!("{a}\n.LB:\n\t.string\t\"two\"\n{b}\n.LA:\n\t.string\t\"one\"\n{code}")
    };
    assert!(same(&plain, &swapped(full, short)));
    let back = format!("{full}\n{other}");
    assert!(same(&plain, &text(&back, short, "")));
    // Back by `.previous`, and in and out of a stack.
    assert!(same(&plain, &text(full, &format!("{other}\n\t.previous"), "")));
    let pushed = full.replace(".section", ".pushsection");
    let [push, pop] = [short.replace(".section", ".pushsection"), "\t.popsection".to_owned()];
    assert!(same(&plain, &text(&pushed, &format!("{pop}\n{push}"), &pop)));

    // Other flags are another section, at the first mention and at a later.
    for flags in ["\"aM\",@progbits,1", "\"aMSw\",@progbits,1", "\"aMS\",@nobits,1"] {
        let odd = format!("{short},{flags}");
        for (a, b) in [(&*odd, ""), (&odd, short), (full, &odd), (&odd, full)] {
            assert!(!same(&plain, &text(a, b, "")), "{a} {b}");
        }
    }
    // One that is never written in full stays as it is written.
    assert!(same(&text(short, "", ""), &text(short, short, "")));
    assert!(!same(&plain, &text(short, "", "")));
    // Sections of a group have their flags each time, and lend them to none.
    let group = |name: &str| format!("\t.section\t.rodata.g,\"aMSG\",@progbits,1,{name},comdat");
    let [one, two, bare] = [group("one"), group("two"), "\t.section\t.rodata.g".to_owned()];
    assert!(same(&text(&one, "", ""), &text(&one, &one, "")));
    for (a, b) in [(&two, ""), (&one, &*two), (&one, &bare)] {
        assert!(!same(&text(&one, "", ""), &text(a, b, "")), "{a} {b}");
    }
}

/// What a section can hold is known behind its short form too: two objects
/// that can be written to are not one.
#[test]
fn wp713_an_object_behind_a_short_section_can_be_written() {
    let text = |second: &str| {
        format!(
            "\t.section\t.data.mine,\"aw\"\n\t.globl\tn\nn:\n\t.long\t2\n\t.text\n\t.globl\tf\nf:\n\
             \tleaq\t.La(%rip), %rax\n\tleaq\t{second}(%rip), %rdx\n\tret\n\
             \t.section\t.data.mine\n.La:\n\t.long\t1\n.Lb:\n\t.long\t1\n"
        )
    };
    let locals = |text: &str| read(text).entities["f"][0].locals.clone();
    assert_eq!(locals(&text(".Lb")), [".La", ".Lb"]);
    assert_eq!(locals(&text(".La")), [".La", ".La"]);
}

/// §3: two texts that differ are not compared if one of them has a mark, and
/// the reason names it. Equal ones need no marks.
#[test]
fn wp713_a_mark_that_a_compiler_wrote_is_found() {
    let text = |mark: char, at: u32| format!("\t.quad\t\"{mark}row\"+{at}\n");
    assert_eq!(marked(&text('a', 28), &text('a', 200)), None);
    assert_eq!(MARKS.len(), 4);
    for (mark, name) in
        [('\u{1}', "U+0001"), ('\u{2}', "U+0002"), ('\u{3}', "U+0003"), ('\u{4}', "U+0004")]
    {
        assert_eq!(marked(&text(mark, 28), &text(mark, 28)), None, "{name}");
        for (a, b) in [(mark, mark), (mark, 'a'), ('a', mark)] {
            let why = marked(&text(a, 28), &text(b, 200)).unwrap_or_default();
            assert!(why.contains(name), "{name}: {why}");
        }
    }
}
