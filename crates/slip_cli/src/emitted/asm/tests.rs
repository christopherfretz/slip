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

/// A symbol stands in an operand, alone or in a name that the compiler makes
/// of it. The assembler takes `$` as a part of a name, and in front of one as
/// that of the instruction.
#[test]
fn wp713_a_symbol_is_a_whole_word() {
    let of = |line: &str| words(line).map(str::to_owned).collect::<Vec<_>>();
    for (line, want) in [
        ("\tcall\t_Zf@PLT", &["_Zf"][..]),
        ("\tmovq\t$_Zv+16, _Zw(%rip)", &["_Zv", "_Zw"]),
        ("\t.section\t.text._Zf,\"axG\",@progbits,_Zf,comdat", &[".text._Zf", "_Zf"]),
        ("\t.quad\tDW.ref._ZTI1S", &["DW.ref._ZTI1S"]),
        ("\tleaq\t_ZN1fUlvE$_0clEv(%rip), %rax", &["_ZN1fUlvE$_0clEv"]),
        ("_Zf.cold:", &["_Zf.cold"]),
        // What the text says, what it is called for a debugger, a comment and
        // a label of the compiler.
        ("\t.string\t\"_Zf\"", &[]),
        ("\t.size\t_Zf, .-_Zf", &[]),
        ("\t.long\t5 # _Zf", &[]),
        ("\tleaq\t.L_Zf(%rip), %rax", &[]),
    ] {
        assert_eq!(of(line), want, "{line}");
    }
}

#[test]
fn wp713_a_made_name_holds_the_longest_symbol_that_is_known() {
    let known = |s: &str| ["_Zf", "_Zf.part.0"].contains(&s);
    let of = |word| inside(word, known).map(|(a, b)| &word[a..b]);
    assert_eq!(of(".text._Zf"), Some("_Zf"));
    assert_eq!(of(".rodata._Zf.str1.1"), Some("_Zf"));
    assert_eq!(of(".text.unlikely._Zf.part.0"), Some("_Zf.part.0"));
    assert_eq!(of(".text._Zfx"), None);
    assert_eq!(of(".text.f"), None);
}

/// Every place of a name is written by the names of the image, and one that
/// the image does not have keeps its bytes.
#[test]
fn wp713_a_text_is_written_with_the_names_of_the_image() {
    let text = |name: &str| {
        format!(
            "\t.section\t.text.{name},\"axG\",@progbits,{name},comdat\n\t.weak\t{name}\n\
             \t.type\t{name}, @function\n{name}:\n\tcall\t{name}\n\tcall\t_Zfx\n\tret\n"
        )
    };
    let names = Names::from([("_Zf".to_owned(), Name::Changed("_Zg".to_owned()))]);
    let found = emitted(&text("_Zf"), &names);
    let image = read(&text("_Zg"));
    // For a report each side keeps the name that it is written with.
    let symbol = |name: &str| format!("symbol: Some({name:?})");
    let entities = format!("{:?}", found.entities);
    assert!(entities.contains(&symbol("_Zf")));
    assert_eq!(entities.replace(&symbol("_Zf"), &symbol("_Zg")), format!("{:?}", image.entities));
    assert_eq!(format!("{:?}", found.attributes), format!("{:?}", image.attributes));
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

/// §3: a mark that stands in one of two texts that differ gives no answer, and
/// the character is named. Two equal texts are equal whatever they hold.
#[test]
fn wp713_a_mark_that_a_compiler_wrote_is_found() {
    let text = |mark: char, at: u32| format!("\t.quad\t\"{mark}row\"+{at}\n");
    for plain in ['a', '\u{3}'] {
        assert_eq!(marked(&text(plain, 28), &text(plain, 200)), None);
    }
    assert_eq!(MARKS.len(), 2);
    for (mark, name) in [('\u{1}', "U+0001"), ('\u{2}', "U+0002")] {
        assert_eq!(marked(&text(mark, 28), &text(mark, 28)), None, "{name}");
        for (a, b) in [(mark, mark), (mark, 'a'), ('a', mark)] {
            let why = marked(&text(a, 28), &text(b, 200)).unwrap_or_default();
            assert!(why.contains(name), "{name}: {why}");
        }
    }
}

/// WP-862 §2: a statement that makes names or reads another file is found
/// wherever the assembler reads one. A name or a string that holds the word is
/// none.
#[test]
fn wp862_a_statement_that_hides_a_name_is_found() {
    let kind = |text: &str| hides(text).map(|none| none.kind);
    for makes in [
        ".macro w p",
        ".irp p, n",
        ".irpc p, n",
        ".altmacro",
        "\t.MACRO w p",
        "nop; .Irp p, n",
        "a: b: .macro w p",
        "a : .macro w p",
        "cmpb $'\", %al; .macro w p",
    ] {
        assert_eq!(kind(&format!("nop\n{makes}\n")), Some(Kind::MakesNames), "{makes}");
    }
    assert_eq!(kind(".include \"a.inc\"\n"), Some(Kind::ReadsAnotherFile));
    for none in
        [".macros", ".ascii \".macro w p\"", "macro:", ".endm", ".incbin \"a\"", "call .macro"]
    {
        assert_eq!(kind(none), None, "{none}");
    }
}

/// §2: a symbol is local if the text defines it, by a label or as a second
/// name, and shows it nowhere, not even before or in the line of another.
#[test]
fn wp713_a_symbol_that_is_shown_is_not_local() {
    let of = |text: &'static str| locals(text).into_iter().collect::<Vec<_>>();
    assert_eq!(of("_Z1fv:\n\tret\n"), ["_Z1fv"]);
    assert_eq!(of("\t.set\t_Z1gv,_Z1fv\n"), ["_Z1gv"]);
    assert_eq!(of("\t.local\t_ZL1a\n\t.comm\t_ZL1a,4,4\n"), ["_ZL1a"]);
    for shown in ["\t.globl\t_Z1fv\n_Z1fv:\n\tret\n", "_Z1fv:\n\tret\n\t.weak\t_Z1fv\n"] {
        assert_eq!(of(shown), [""; 0], "{shown}");
    }
    assert_eq!(of("\t.weak\t_Z1gv\n\t.set\t_Z1gv,_Z1fv\n"), [""; 0]);
    assert_eq!(of("_Z1fv:\n\tnop; .globl _Z1fv\n"), [""; 0]);
}

/// WP-862 §2: which values say what a name stands for, and which line names a
/// symbol in a form that is not read.
#[test]
fn wp862_a_value_that_is_not_read_defines_nothing() {
    for value in [
        "_Zf",
        ".Lx",
        ".Lx+8",
        ".Lx - 0x10",
        ".",
        ".+4",
        ". + 0",
        ".-4",
        "__cxx_global_var_init.1+4",
    ] {
        let text = format!("\t.set\t_Za, {value}\n");
        assert_eq!(locals(&text).into_iter().collect::<Vec<_>>(), ["_Za"], "{value}");
        assert_eq!(unread_form(&text, "_Za"), None, "{value}");
    }
    for value in
        ["_Zf+4", ".Lx-.Ly", ".Lx+8+8", ".Lx+", "_Zf-_Zg", "7", ".-_Zf", ".Lx; nop", "=.Lx"]
    {
        for (form, line) in
            [(".set", format!("\t.set\t_Za, {value}")), ("=", format!("_Za = {value}"))]
        {
            assert_eq!(locals(&line), BTreeSet::new(), "{line}");
            assert_eq!(unread_form(&line, "_Za"), Some(form), "{line}");
        }
    }
    assert_eq!(unread_form("\t.symver\t_Za, b@V1\n", "_Za"), Some(".symver"));
    // A use, an attribute, what is left out, and another symbol.
    for line in [
        ".quad\t_Za",
        ".quad\t_Zb, _Za",
        ".type\t_Za, @object",
        ".size\t_Za, 8",
        ".symver\t_Zab, c@V1",
        "call\t_Za",
        "mov\t_Za, %eax",
    ] {
        assert_eq!(unread_form(line, "_Za"), None, "{line}");
    }
    // It goes to another place, and names nothing.
    assert_eq!(locals(". = . + 8\n"), BTreeSet::new());
}
