//! `spec/landed/migrate/WP-713.md` §3: the slots of a function, on what g++
//! writes, on such a text with one thing changed, and on texts by hand.

use slip_model::Digest;
use slip_model::keys::KeyKind;

use super::super::judge::demangle;
use super::super::names::Entity;
use super::super::tests::filter;
use super::*;

/// What a compiler writes without and with the names of the operands.
type Pair = [String; 2];

/// Some variables of `legacy` moved to `acme`.
fn verdict(source: &Pair, image: &Pair) -> Verdict {
    verdict_in("acme", source, image)
}

/// The same with another name in the place of `acme`.
fn verdict_in(space: &'static str, source: &Pair, image: &Pair) -> Verdict {
    let names: Vec<String> = (0..9).map(|n| format!("legacy::v{n}")).collect();
    let entity = |name: &'static str| Entity {
        kind: KeyKind::Variable,
        path: name,
        display: name,
        moved: true,
    };
    let names = names.into_iter().map(|name| entity(name.leak()));
    let moved = Moved::new("legacy", space, names);
    let verbose = |of_image: bool| Ok(if of_image { image } else { source }[1].clone());
    let filter = filter();
    let read = |names: &[&str]| demangle(&filter, names);
    compare(&source[0], &image[0], &moved, read, verbose).unwrap().verdict
}

fn differs(source: &Pair, image: &Pair) -> bool {
    let Verdict::Differs { why, .. } = verdict(source, image) else { return false };
    // The reason is for a reader: without marks.
    assert!(!why.contains(char::is_control), "{why:?}");
    true
}

/// A function by hand. What stands behind `#` in a line are the names of its
/// operands.
fn by_hand(lines: &[&str]) -> Pair {
    let mut out = Pair::default();
    let start = ["\t.text", "_Z1fv:", ".LFB0:", "\t.cfi_startproc"];
    let end = ["\tret\t#", "\t.cfi_endproc"];
    for line in start.iter().chain(lines).chain(&end) {
        let end = line.find("\t#").unwrap_or(line.len());
        out[0].extend([&line[..end], "\n"]);
        out[1].extend([line, "\n"]);
    }
    out
}

const FRAME: [&str; 2] = ["\tsubq\t$40, %rsp\t#,", "\t.cfi_def_cfa_offset 48"];

/// `body` in a frame of 40 bytes.
fn framed(body: &[&str]) -> Pair {
    by_hand(&[&FRAME, body].concat())
}

/// §3: slots of one size that are exchanged at every use are equal, and
/// anything less is not.
#[test]
fn wp713_a_slot_has_to_be_exchanged_at_every_use() {
    let text = |[a, b, c, d]: [&str; 4]| {
        framed(&[
            &format!("\tmovq\t%rax, {a}(%rsp)\t# tmp1, %sfp"),
            &format!("\tmovq\t%rdx, {b}(%rsp)\t# tmp2, %sfp"),
            &format!("\tmovq\t{c}(%rsp), %rdi\t# %sfp,"),
            &format!("\tmovq\t{d}(%rsp), %rsi\t# %sfp,"),
        ])
    };
    // One below the pointer, where a function that calls none may keep it.
    let below = text(["-8", "8", "-8", "8"]);
    assert_eq!(verdict(&below, &text(["8", "-8", "8", "-8"])), Verdict::Equal);
    assert!(differs(&below, &text(["8", "-8", "-8", "8"])));
    let source = text(["8", "16", "8", "16"]);
    assert_eq!(verdict(&source, &source), Verdict::Equal);
    assert_eq!(verdict(&source, &text(["16", "8", "16", "8"])), Verdict::Equal);
    for wrong in [
        ["8", "16", "16", "8"],
        ["16", "8", "8", "16"],
        ["16", "8", "16", "16"],
        ["8", "8", "8", "8"],
        ["16", "16", "16", "16"],
        // Another place than one the source has.
        ["16", "24", "16", "24"],
    ] {
        assert!(differs(&source, &text(wrong)), "{wrong:?}");
    }
}

/// §3: each slot has one other, and each function has one other. The second is
/// not in the first where the functions use different slots.
#[test]
fn wp713_a_slot_and_its_function_have_one_other() {
    let mixed = |slots: &[(Slot, Slot)]| {
        let found = Exchanged { slots: slots.to_vec(), raw: Default::default() };
        !mixed(&[("f()", found)]).is_empty()
    };
    let exchanged = [((0, 8), (0, 16)), ((0, 16), (0, 8))];
    assert!(!mixed(&exchanged));
    assert!(mixed(&exchanged[..1]));
    // One slot with two others, on either side.
    let same = ((0, 8), (0, 8));
    assert!(mixed(&[same, ((0, 8), (0, 16)), ((0, 16), (0, 24))]));
    assert!(mixed(&[same, ((0, 16), (0, 8))]));
    // One function with two others.
    assert!(!mixed(&[same, ((1, 16), (1, 16))]));
    assert!(mixed(&[same, ((0, 16), (1, 16))]));
    assert!(mixed(&[same, ((1, 16), (0, 16))]));
}

/// §3: the names are asked for where a place on the stack differs, also if
/// something else does: the reason is then that alone. A difference that has
/// nothing to do with the stack takes no compile. Where there are no names the
/// numbers decide, and the reason says why there are none.
#[test]
fn wp713_names_are_asked_for_only_where_places_on_the_stack_differ() {
    let text = |at: &str, to: &str| {
        framed(&[
            &format!("\tmovq\t%rax, {at}(%rsp)\t# tmp1, %sfp"),
            &format!("\tmovq\t{at}(%rsp), %rdx\t# %sfp,"),
            &format!("\tmovq\t%rdx, {to}\t#,"),
        ])
    };
    let source = text("8", "%rdi");
    for (image, asked) in [
        (text("8", "%rdi"), false),
        (text("8", "%rsi"), false),
        (text("16", "%rsi"), true),
        (text("16", "%rdi"), true),
    ] {
        let calls = std::cell::Cell::new(false);
        let verbose = |_| {
            calls.set(true);
            Err("no names".to_owned())
        };
        let filter = filter();
        let read = |names: &[&str]| demangle(&filter, names);
        let moved = Moved::new("legacy", "acme", std::iter::empty());
        let found = compare(&source[0], &image[0], &moved, read, verbose).unwrap();
        assert_eq!(calls.get(), asked, "{}", image[0]);
        if let Verdict::Differs { why, .. } = found.verdict {
            assert_eq!(why.ends_with("`; no names"), asked, "{why}");
        }
    }
}

/// §3: the slots are read of the versions of g++ that tests hold, and the
/// reason names any other one. A number of the distributor is not the version.
#[test]
fn wp713_the_slots_of_two_versions_are_read() {
    let known = |version: &str| {
        let version = version.to_owned();
        known(&Compiler { program: "c++".into(), version, content: Digest([0; 32]) })
    };
    for version in [
        "g++-13 (Debian 13.3.0-16) 13.3.0",
        "g++ (Ubuntu 13.3.0-6ubuntu2) 13.3.0",
        "g++ (Debian 14.2.0-19) 14.2.0",
        "g++ (GCC) 14.2.0",
        "g++ (GCC) 13.3.1 20240611 (Red Hat 13.3.1-2)",
        "g++ (crosstool-NG 1.26.0) 14.2.0",
        "g++ (Buildroot 2024.02.1) 13.3.0",
    ] {
        assert_eq!(known(version), Ok(()), "{version}");
    }
    for (version, name) in [
        ("g++ (Acme SDK 14.1) 15.1.0", "g++ 15.1.0"),
        ("g++ (Acme SDK 13.0) 12.4.0", "g++ 12.4.0"),
        ("g++ (Acme SDK 14.2.0) 15.1.0", "g++ 15.1.0"),
        ("g++ (Acme (14.2.0) 13.3.0) 16.1.0", "g++ 16.1.0"),
        ("icpc (ICC) 13.0.1 20121010", "g++ 13.0.1"),
        ("g++ (GCC) 12.4.0", "g++ 12.4.0"),
        ("g++ (GCC) 13.1.0", "g++ 13.1.0"),
        ("g++ (GCC) 13.4.0", "g++ 13.4.0"),
        ("g++ (GCC) 14.0.1 20240411 (Red Hat 14.0.1-0)", "g++ 14.0.1"),
        ("g++ (GCC) 14.3.0", "g++ 14.3.0"),
        ("g++ (GCC) 15.1.0", "g++ 15.1.0"),
        ("g++ (GCC) 16.1.0", "g++ 16.1.0"),
        ("g++ (GCC) 13.3", "g++ 13.3"),
        ("g++ (GCC) 14.2.x", "g++ 14.2.x"),
        ("Debian clang version 14.2.0", "clang 14.2.0"),
        ("Debian clang version 19.1.7 (3+b1)", "clang 19.1.7"),
        ("cc", "g++ of an unknown version"),
        ("cc (GCC 14.2.0", "g++ of an unknown version"),
    ] {
        assert_eq!(known(version), Err(format!("the stack slots of {name} are not read")));
    }
}

/// Each function whose slots are others is named, and not only the first.
#[test]
fn wp713_each_function_with_other_slots_names_its_units() {
    let text = |g: &str, [a, b]: [&str; 2]| {
        let one = framed(&[
            &format!("\tmovq\t%rax, {a}(%rsp)\t# tmp1, %sfp"),
            &format!("\tmovq\t%rdx, {b}(%rsp)\t# tmp2, %sfp"),
            "\tmovq\t8(%rsp), %rdi\t# %sfp,",
        ]);
        one.map(|text| text.replace("_Z1fv", "_Z1av") + &text.replace("_Z1fv", g))
    };
    let source = text("_ZN6legacy1gEv", ["8", "16"]);
    let image = text("_ZN4acme1gEv", ["16", "8"]);
    let moved = super::super::tests::functions(&["legacy::g()"], &[]);
    let filter = filter();
    let verbose = |of_image: bool| Ok(if of_image { &image } else { &source }[1].clone());
    let read = |names: &[&str]| demangle(&filter, names);
    let found = compare(&source[0], &image[0], &moved, read, verbose).unwrap();
    let Verdict::Differs { first, why, movers } = found.verdict else { panic!("{found:?}") };
    assert_eq!((&*first, &*why), ("a()", "it uses another place on the stack"));
    assert_eq!(movers, BTreeSet::from(["legacy::g".to_owned()]));
}

/// §3: two slots of which only a part is used at some place. Each part has
/// to go with its slot, whatever number it has.
#[test]
fn wp713_a_part_of_a_slot_goes_with_it() {
    let text = |[a, b, c, d]: [&str; 4]| {
        framed(&[
            &format!("\tmovq\t%rax, {a}(%rsp)\t# tmp1, %sfp"),
            &format!("\tmovq\t%rdx, {b}(%rsp)\t# tmp2, %sfp"),
            &format!("\tmovl\t{c}(%rsp), %edi\t# %sfp,"),
            &format!("\tmovl\t{d}(%rsp), %esi\t# %sfp,"),
        ])
    };
    let source = text(["8", "16", "12", "20"]);
    assert_eq!(verdict(&source, &text(["16", "8", "20", "12"])), Verdict::Equal);
    // Each number has one other at every use, and the parts are exchanged.
    assert!(differs(&source, &text(["8", "16", "20", "12"])));
    assert!(differs(&source, &text(["16", "8", "12", "20"])));
    // The other half.
    assert!(differs(&source, &text(["16", "8", "16", "8"])));
    // Slots of two sizes.
    let sizes = |[a, b, c, d]: [&str; 4]| {
        framed(&[
            &format!("\tmovaps\t%xmm0, {a}(%rsp)\t# tmp1, %sfp"),
            &format!("\tmovq\t%rdx, {b}(%rsp)\t# tmp2, %sfp"),
            &format!("\tmovq\t{c}(%rsp), %rdi\t# %sfp,"),
            &format!("\tmovq\t{d}(%rsp), %rsi\t# %sfp,"),
        ])
    };
    assert!(differs(&sizes(["0", "16", "0", "16"]), &sizes(["0", "16", "16", "0"])));
    let source = sizes(["0", "16", "8", "16"]);
    assert_eq!(verdict(&source, &sizes(["16", "0", "24", "0"])), Verdict::Equal);
    // They overlap in the image.
    assert!(differs(&source, &sizes(["8", "16", "16", "16"])));
}

/// §3: a use of a slot that stands for something else in the other text is
/// compared by its number, and then nothing is exchanged in the function: the
/// upper half of the first slot is a variable in the image.
#[test]
fn wp713_a_use_that_is_no_slot_in_the_other_text_is_compared_by_its_number() {
    let text = |[whole, half]: [&str; 2], name: &str| {
        framed(&[
            &format!("\tmovq\t%rax, {whole}(%rsp)\t# tmp1, %sfp"),
            &format!("\tmovl\t%edx, {half}(%rsp)\t# tmp2, %sfp"),
            &format!("\tmovl\t12(%rsp), %edi\t# {name},"),
            &format!("\tmovl\t{half}(%rsp), %esi\t# %sfp,"),
        ])
    };
    let (source, image) = (text(["8", "16"], "%sfp"), text(["16", "8"], "a"));
    assert!(differs(&source, &image));
    assert!(differs(&image, &source));
}

/// §3: nothing is exchanged in a function with a line that says something
/// else of the stack than that a register is kept there.
#[test]
fn wp713_a_slot_that_is_more_than_a_slot_is_compared_by_its_number() {
    let text = |[a, b]: [&str; 2], more: &[&str]| {
        let lines = [
            format!("\tmovq\t%rax, {a}(%rsp)\t# tmp1, %sfp"),
            format!("\tmovq\t%rdx, {b}(%rsp)\t# tmp2, %sfp"),
            format!("\tmovq\t{a}(%rsp), %rdi\t# %sfp,"),
            format!("\tmovq\t{b}(%rsp), %rsi\t# %sfp,"),
        ];
        let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
        framed(&[&lines, more].concat())
    };
    let pair = |more: &[&str]| (text(["8", "16"], more), text(["16", "8"], more));
    for right in [
        &["\tleaq\t24(%rsp), %rdi\t#, tmp3", "\tmovl\t$1, 24(%rsp)\t#, a"][..],
        &["\tmovq\t%rsp, %rdi\t#,", "\tcall\t_Z1gPv@PLT\t#"],
        &[
            "\tpushq\t$1\t#",
            "\t.cfi_adjust_cfa_offset 8",
            "\tpopq\t%rax\t#",
            "\t.cfi_adjust_cfa_offset -8",
        ],
    ] {
        let (source, image) = pair(right);
        assert_eq!(verdict(&source, &image), Verdict::Equal, "{right:?}");
    }
    for wrong in [
        // Its address is taken.
        &["\tleaq\t8(%rsp), %rdi\t#, tmp3", "\tcall\t_Z1gPv@PLT\t#"][..],
        &["\tleaq\t12(%rsp), %rdi\t#, tmp3"],
        // Something else is written there, also from below or with an index.
        &["\tmovl\t$1, 12(%rsp)\t#, a"],
        &["\tmovq\t$1, 4(%rsp)\t#, a"],
        &["\tmovdqu\t%xmm0, (%rsp)\t# tmp3, a"],
        &["\tmovl\t$1, 8(%rsp,%rax,4)\t#, a"],
        &["\tfxsave\t(%rsp)\t# a"],
        // A slot through another register, or in a line not understood.
        &["\tmovq\t8(%rbx), %rdi\t# %sfp,"],
        &["\tnewop\t24(%rsp), %rdi\t# %sfp,"],
        &["\tmovq\tx+8(%rsp), %rdi\t# %sfp,"],
        &["\taddq\t8(%rsp), %rdi, %rdi\t# %sfp,"],
        // Another frame, or a pointer that is moved without a word on it.
        &["\tmovq\t%rsp, %rbp\t#,", "\t.cfi_def_cfa_register 6"],
        &["\tandq\t$-32, %rsp\t#,"],
        &["\tleaq\t-8(%rsp), %rsp\t#,"],
        &["\tpushq\t$1\t#", "\tcall\t_Z1gPv@PLT\t#"],
        &["\tpopq\t8(%rsp)\t# %sfp"],
        &["\t.cfi_escape 0xf,0x3,0x76,0x58,0x6"],
        // Inline assembly.
        &["#APP", "\tnop", "#NO_APP"],
    ] {
        let (source, image) = pair(wrong);
        assert_eq!(verdict(&source, &source), Verdict::Equal, "{wrong:?}");
        assert!(differs(&source, &image), "{wrong:?}");
    }
}

/// §3: a slot is where it is in the frame, not at a number from the stack
/// pointer, which moves.
#[test]
fn wp713_a_slot_is_a_place_in_the_frame() {
    let text = |[a, b, c, d]: [&str; 4]| {
        framed(&[
            &format!("\tmovq\t%rax, {a}(%rsp)\t# tmp1, %sfp"),
            &format!("\tmovq\t%rdx, {b}(%rsp)\t# tmp2, %sfp"),
            "\tpushq\t$1\t#",
            "\t.cfi_adjust_cfa_offset 8",
            &format!("\tmovq\t{c}(%rsp), %rdi\t# %sfp,"),
            &format!("\tpushq\t{d}(%rsp)\t# %sfp"),
            "\t.cfi_adjust_cfa_offset 8",
            "\taddq\t$16, %rsp\t#,",
            "\t.cfi_adjust_cfa_offset -16",
        ])
    };
    let source = text(["8", "16", "16", "24"]);
    assert_eq!(verdict(&source, &text(["16", "8", "24", "16"])), Verdict::Equal);
    assert!(differs(&source, &text(["16", "8", "16", "24"])));
    // Each number of the source has one of the image: 8 has 16 and 16 has 8.
    assert!(differs(&text(["8", "16", "24", "16"]), &text(["16", "8", "24", "8"])));
}

/// §3: the cold part of a function has its frame, whether its label stands
/// behind the start of the frame, as g++ writes it, or before.
#[test]
fn wp713_a_cold_part_has_the_slots_of_its_function() {
    for start in [["\t.cfi_startproc", "_Z1fv.cold:"], ["_Z1fv.cold:", "\t.cfi_startproc"]] {
        let text = |[a, b]: [&str; 2], [c, d]: [&str; 2]| {
            framed(&[
                &format!("\tmovq\t%rax, {a}(%rsp)\t# tmp1, %sfp"),
                &format!("\tmovq\t%rdx, {b}(%rsp)\t# tmp2, %sfp"),
                "\tjne\t.L3\t#,",
                "\t.cfi_endproc",
                "\t.section\t.text.unlikely",
                start[0],
                start[1],
                ".LFSB0:",
                "\t.cfi_def_cfa_offset 48",
                ".L3:",
                &format!("\tmovq\t{c}(%rsp), %rdi\t# %sfp,"),
                &format!("\tmovq\t{d}(%rsp), %rsi\t# %sfp,"),
            ])
        };
        let source = text(["8", "16"], ["8", "16"]);
        assert_eq!(verdict(&source, &text(["16", "8"], ["16", "8"])), Verdict::Equal);
        assert!(differs(&source, &text(["16", "8"], ["8", "16"])));
        assert!(differs(&source, &text(["8", "16"], ["16", "8"])));
    }
}

/// §3: the names are read only where the two texts are the same but for
/// them, and a comment of the program is none.
#[test]
fn wp713_names_come_from_the_compiler_only() {
    let text = |a: &str, b: &str| {
        framed(&[
            &format!("\tmovq\t%rax, {a}(%rsp)\t# tmp1, %sfp"),
            &format!("\tmovq\t{b}(%rsp), %rdi\t# %sfp,"),
            "\tmovq\t%rdi, 16(%rsp)\t# tmp1, %sfp",
        ])
    };
    let [plain, verbose] = text("8", "8");
    let marked = |plain: &str, verbose: &str| marked(plain, verbose).ok().flatten();
    assert!(marked(&plain, &verbose).is_some());
    assert!(marked(&plain, &verbose.replace("%rdi", "%rsi")).is_none());
    assert!(marked(&plain, &verbose.replace("\tret\t#\n", "")).is_none());
    assert!(marked(&plain, &format!("{verbose}\tnop\n")).is_none());
    assert!(marked(&plain, &verbose.replace("\t.cfi_endproc\n", "")).is_none());
    // The program wrote the names itself.
    assert!(marked(&verbose, &verbose).is_none());
    let source = format!("# a.cpp:1:   f();\n{verbose}");
    assert_eq!(marked(&plain, &source), marked(&plain, &verbose));
}

/// §3: a slot is as wide as the instruction that uses it. Taken for less, each
/// of these would leave a part of the first slot for a second one, and the
/// image that reads the part of the other slot would be equal.
#[test]
fn wp713_each_width_is_the_one_of_the_instruction() {
    let (byte, long, quad) =
        (["movzbl", "movb", "%al"], ["movl", "movl", "%eax"], ["movq", "movq", "%rax"]);
    for (whole, [load, store, reg], part, other) in [
        ("movzwl\t0(%rsp), %ecx\t# %sfp,", byte, 1, 8),
        ("movd\t%xmm0, 0(%rsp)\t# t, %sfp", byte, 1, 8),
        ("movss\t%xmm0, 0(%rsp)\t# t, %sfp", byte, 1, 8),
        ("movl\t%ecx, 0(%rsp)\t# t, %sfp", byte, 1, 8),
        ("call\t*0(%rsp)\t# %sfp", byte, 1, 8),
        ("movsd\t%xmm0, 0(%rsp)\t# t, %sfp", long, 4, 8),
        ("vmovdqa\t%ymm0, 0(%rsp)\t# t, %sfp", quad, 16, 32),
        ("vmovdqa64\t%zmm0, 0(%rsp)\t# t, %sfp", quad, 32, 64),
        // Not known: `t` is ten bytes.
        ("fstpt\t0(%rsp)\t# %sfp", byte, 1, 16),
        ("fstpl\t0(%rsp)\t# %sfp", long, 4, 8),
    ] {
        let text = |a: i32, b: i32| {
            framed(&[
                &format!("\t{whole}"),
                &format!("\t{load}\t{a}(%rsp), %edi\t# %sfp,"),
                &format!("\t{store}\t{reg}, {b}(%rsp)\t# u, %sfp"),
                &format!("\t{load}\t{b}(%rsp), %esi\t# %sfp,"),
            ])
        };
        assert!(differs(&text(part, other), &text(other, part)), "{whole}");
    }
}

/// §3: what else has to hold for two slots to be exchanged: one name for each
/// operand, behind a `#`, no address of the frame, the end of the widest part,
/// and a place that the same function has in the source.
#[test]
fn wp713_each_condition_of_an_exchange_is_needed() {
    let swap = |more: &[&str], load: &str| {
        [[0, 16], [16, 0]].map(|[a, b]| {
            let lines = [
                format!("\tmovaps\t%xmm0, {a}(%rsp)\t# t, %sfp"),
                format!("\tmovaps\t%xmm1, {b}(%rsp)\t# u, %sfp"),
                format!("\tmovl\t{}(%rsp), %edi\t# {load}", a + 4),
                format!("\tmovl\t{}(%rsp), %esi\t# {load}", b + 4),
            ];
            framed(&[&lines.iter().map(|l| &**l).collect::<Vec<_>>()[..], more].concat())
        })
    };
    let [source, image] = swap(&[], "%sfp,");
    assert_eq!(verdict(&source, &image), Verdict::Equal);
    // Behind the part that is read last, and the address of the first.
    for more in [&["\tmovl\t$1, 12(%rsp)\t#, a"][..], &["\tmovq\t%rsp, %rdi\t#,"]] {
        let [source, image] = swap(more, "%sfp,");
        assert!(differs(&source, &image), "{more:?}");
    }
    // One name for two operands.
    let [source, image] = swap(&[], "%sfp");
    assert!(differs(&source, &image));
    // The names of another instruction.
    let [source, image] = swap(&["\tcall\t_Z1gv\t#"], "%sfp,");
    let other = |[plain, names]: Pair| [plain.replace("_Z1gv", "_Z1g"), names];
    assert!(differs(&other(source), &other(image)));
    // A place that only another function of the source has.
    let text = |name: &str, [a, b]: [i32; 2]| {
        framed(&[
            &format!("\tmovq\t%rax, {a}(%rsp)\t# t, %sfp"),
            &format!("\tmovq\t%rdx, {b}(%rsp)\t# u, %sfp"),
            &format!("\tmovq\t{a}(%rsp), %rdi\t# %sfp,"),
        ])
        .map(|text| text.replace("_Z1fv", name))
    };
    let both = |f, g| {
        let ([p, v], [q, w]) = (text("_Z1fv", f), text("_Z1gv", g));
        [p + &q, v + &w]
    };
    assert!(differs(&both([8, 16], [8, 24]), &both([8, 24], [8, 16])));
}

/// §3: two slots are not exchanged in a function that takes the address of the
/// stack by a shorter name, or that has a frame pointer to give back.
#[test]
fn wp713_a_function_with_another_way_to_the_stack_is_not_read() {
    let text = |line: &str, [a, b]: [&str; 2]| {
        framed(&[
            &format!("\tmovq\t%rax, {a}(%rsp)\t# t, %sfp"),
            &format!("\tmovq\t%rdx, {b}(%rsp)\t# u, %sfp"),
            line,
            "\tcall\t_Z1gv\t#",
            &format!("\tmovq\t{a}(%rsp), %rdi\t# %sfp,"),
            &format!("\tmovq\t{b}(%rsp), %rsi\t# %sfp,"),
        ])
    };
    let exchanged = |line: &str| verdict(&text(line, ["0", "8"]), &text(line, ["8", "0"]));
    assert_eq!(exchanged("\tmovl\t%eax, %edi\t#,"), Verdict::Equal);
    for line in ["\tmovl\t%esp, %edi\t#,", "\tmovw\t%sp, %di\t#,", "\tleave"] {
        assert!(matches!(exchanged(line), Verdict::Differs { .. }), "{line}");
    }
}

/// §3: a cold part that does not say `.cfi_startproc` is not known for a part
/// of its function. It uses another slot than the hot part of the image does,
/// so no slot of the text is read, and the reason says why.
#[test]
fn wp713_a_stack_pointer_outside_of_all_functions_is_seen() {
    let text = |[a, b]: [&str; 2], cold: &str| {
        let mut out = framed(&[
            &format!("\tmovq\t%rax, {a}(%rsp)\t# t, %sfp"),
            &format!("\tmovq\t%rdx, {b}(%rsp)\t# u, %sfp"),
            &format!("\tmovq\t{a}(%rsp), %rdi\t# %sfp,"),
            &format!("\tmovq\t{b}(%rsp), %rsi\t# %sfp,"),
            "\tjmp\t_Z1fv.cold\t#",
        ]);
        let plain = cold.split("\t#").next().unwrap();
        for (out, line) in out.iter_mut().zip([plain, cold]) {
            out.extend(["_Z1fv.cold:\n", line, "\n"]);
        }
        out
    };
    let exchanged = |cold| verdict(&text(["0", "8"], cold), &text(["8", "0"], cold));
    assert_eq!(exchanged("\tmovq\t%rax, %rdi\t#,"), Verdict::Equal);
    for cold in ["\tmovq\t0(%rsp), %rdi\t# %sfp,", "\tmovl\t%esp, %edi\t#,"] {
        let Verdict::Differs { why, .. } = exchanged(cold) else { panic!("{cold}") };
        assert!(why.ends_with(OUTSIDE), "{why}");
    }
}

/// §3: a reason shows the lines as the compiler wrote them, without what was
/// added to them for the slots.
#[test]
fn wp713_a_reason_has_no_marks() {
    let text = |[a, b]: [&str; 2], to: &str| {
        framed(&[
            &format!("\tmovq\t%rax, {a}(%rsp)\t# t, %sfp"),
            &format!("\tmovq\t%rdx, {b}(%rsp)\t# u, %sfp"),
            &format!("\tmovq\t{a}(%rsp), {to}\t# %sfp,"),
        ])
    };
    let found = verdict(&text(["8", "16"], "%rdi"), &text(["16", "8"], "%rsi"));
    let Verdict::Differs { why, .. } = found else { panic!("{found:?}") };
    assert_eq!(why, "`movq %rax, 8(%rsp)` became `movq %rax, 16(%rsp)`");
}

/// §3: the marks of a slot are read only in a text that got them here. In any
/// other one they are characters like all others and hide nothing.
#[test]
fn wp713_marks_that_the_text_had_before_are_not_read() {
    let text = |at: u32| format!("at:\n\t.quad\t8\u{3}0,0,0\u{4}+{at}\n");
    let moved = Moved::new("legacy", "acme", std::iter::empty());
    let read = |names: &[&str]| Ok(names.iter().map(|n| (*n).to_owned()).collect());
    let found = |marked: bool, a: &str, b: &str| {
        compare::compared(a, b, &moved, marked, read).unwrap().verdict
    };
    assert_eq!(found(false, &text(28), &text(28)), Verdict::Equal);
    // Another place of the same slot, which only marks explain.
    let other = text(28).replace('8', "9").replace("29", "28");
    assert_eq!(found(true, &text(28), &other), Verdict::Equal);
    assert!(matches!(found(false, &text(28), &other), Verdict::Differs { .. }));
}

/// §3 with g++ itself. On `AArch64` it names the slots in other operands,
/// which are not read.
#[cfg(target_arch = "x86_64")]
mod with_gcc {
    use super::super::super::tests::{emitted_with, known_gccs};
    use super::*;

    /// Nine addresses, of which registers hold seven at once.
    const NINE: &str = "BEFORE
namespace legacy { extern int v0, v1, v2, v3, v4, v5, v6, v7, v8; }
void use(int *);
bool more();
void put(long *);
void f() {
  START
  if (more()) {
    use(&legacy::v0); use(&legacy::v1); use(&legacy::v2); use(&legacy::v3); use(&legacy::v4);
    use(&legacy::v5); use(&legacy::v6); use(&legacy::v7); use(&legacy::v8);
  }
  use(&legacy::v0); use(&legacy::v1); use(&legacy::v2); use(&legacy::v3); use(&legacy::v4);
  use(&legacy::v5); use(&legacy::v6); LAST
}
";
    const STANDARDS: [&str; 2] = ["-std=c++17", "-std=c++23"];

    /// `text` with `edit` made of each line that names a slot, given its number
    /// among them.
    fn edited(text: &Pair, edit: impl Fn(usize, &str) -> String) -> Pair {
        let named = named(&text[0], &text[1]).unwrap();
        let mut n = 0;
        let mut out = Pair::default();
        for (line, names) in named {
            let mut line = line.to_owned();
            if names.split(',').any(|name| name.trim() == SPILLED) && line.contains("(%rsp") {
                line = edit(n, &line);
                n += 1;
            }
            out[0].extend([&line, "\n"]);
            out[1].extend([&line, "\t#", names, "\n"]);
        }
        out
    }

    /// `line` with the slots at `a` and `b` exchanged.
    fn exchanged(line: &str, a: &str, b: &str) -> String {
        let (a, b) = (format!("{a}(%rsp)"), format!("{b}(%rsp)"));
        if line.contains(&a) { line.replace(&a, &b) } else { line.replace(&b, &a) }
    }

    /// Each text of a program without and with the names.
    fn compiled(gcc: &str, name: &str, flags: &[&str], programs: &[String]) -> Vec<Pair> {
        let programs: Vec<&str> = programs.iter().map(String::as_str).collect();
        let texts = |own: &[&str]| {
            let name = format!("{gcc}-{name}{}", own.concat());
            emitted_with(&name, gcc, flags, own, &programs)
        };
        let (plain, named) = (texts(&[]), texts(&["-fverbose-asm"]));
        plain.into_iter().zip(named).map(|(plain, named)| [plain, named]).collect()
    }

    fn program(before: &str, start: &str, last: &str) -> String {
        NINE.replace("BEFORE", before).replace("START", start).replace("LAST", last)
    }

    const SAME: &str = "use(&legacy::v7); use(&legacy::v8);";

    /// The numbers of the slots of `text`, and how many lines use one.
    fn slots(text: &Pair) -> (BTreeSet<String>, usize) {
        let mut all = BTreeSet::new();
        let lines = std::cell::Cell::new(0);
        let seen = std::cell::RefCell::new(&mut all);
        edited(text, |_, line| {
            let number = line.split("(%rsp").next().unwrap();
            let number = number.rsplit(|c| !of_number(c)).next().unwrap();
            seen.borrow_mut().insert(number.to_owned());
            lines.set(lines.get() + 1);
            line.to_owned()
        });
        (all, lines.get())
    }

    /// What the rule takes from g++, for each version that is known: the
    /// names change nothing but comments, and `%sfp` is on no place of a
    /// variable, an array or a register saved for the caller. With this
    /// `-mtune` g++ saves those by a `mov`, as it does a spilled one.
    #[test]
    fn wp713_gcc_names_the_slots_of_spilled_registers_alone() {
        const PROGRAM: &str = "int g(int); void use(int *);
int f(int a, int b, int c, int d, int e, int h) {
  int array[6]; int variable = a;
  array[2] = b; use(array); use(&variable);
  int s = g(a), t = g(b), u = g(c), v = g(d), w = g(e), x = g(h), y = g(a + 1), z = g(b + 1);
  use(array); use(&variable);
  return s * t + u * v + w * x + y * z + array[1] + variable + a + b * c + d * e * h;
}
";
        for gcc in known_gccs() {
            for standard in STANDARDS {
                for level in ["-O1", "-O2", "-O3"] {
                    let at = format!("{gcc} {standard} {level}");
                    let flags = [standard, level, "-fPIC", "-mtune=k8"];
                    let texts = compiled(gcc, "names", &flags, &[PROGRAM.to_owned()]);
                    let [plain, verbose] = &texts[0];
                    // Without comments and the space before them, line by line.
                    let bare = |text: &str| -> Vec<String> {
                        let lines = text.lines().map(|l| l.split('#').next().unwrap().trim_end());
                        lines.filter(|l| !l.is_empty()).map(str::to_owned).collect()
                    };
                    assert_eq!(bare(plain), bare(verbose), "{at}");

                    // The frame is made behind the saves and gone before the
                    // registers are back, so a number is one place between.
                    let lines = verbose.lines().skip_while(|l| !l.contains("subq\t$"));
                    let body: Vec<_> = lines.take_while(|l| !l.contains("addq\t$")).collect();
                    let named = |of: &dyn Fn(&str) -> bool| -> BTreeSet<&str> {
                        let lines = body.iter().filter(|l| of(l));
                        let places = lines.filter_map(|l| l.split_once("(%rsp)"));
                        places.map(|(l, _)| l.rsplit([' ', '\t', ',']).next().unwrap()).collect()
                    };
                    let spilled = named(&|l| l.contains(SPILLED));
                    let own = named(&|l| l.contains("variable") || l.contains("array["));
                    assert!(spilled.len() > 1 && own.len() > 1, "{at}: {spilled:?} {own:?}");
                    assert!(spilled.is_disjoint(&own), "{at}: {spilled:?} {own:?}");
                    let other = named(&|l| !l.contains(SPILLED));
                    assert!(spilled.is_disjoint(&other), "{at}: {spilled:?} {other:?}");
                    let callers = ["%rbx", "%rbp", "%r12", "%r13", "%r14", "%r15"];
                    let before = verbose.lines().take_while(|l| !l.contains("subq\t$"));
                    let saves: Vec<_> = before
                        .filter(|l| l.contains("(%rsp)") && callers.iter().any(|r| l.contains(r)))
                        .collect();
                    assert_eq!(saves.len(), callers.len(), "{at}: {saves:?}");
                    assert!(saves.iter().all(|l| !l.contains(SPILLED)), "{at}: {saves:?}");
                }
            }
        }
    }

    /// A renamed namespace gives the addresses another order.
    #[test]
    fn wp713_slots_that_gcc_exchanged_are_equal() {
        let gccs = known_gccs().into_iter();
        for (gcc, standard) in gccs.flat_map(|gcc| STANDARDS.map(|standard| (gcc, standard))) {
            for level in ["-O2", "-O3"] {
                let source = program("", "", SAME);
                let programs = [source.replace("legacy", "acme"), source];
                let name = format!("slots{standard}{level}");
                let texts = compiled(gcc, &name, &[standard, level, "-fPIC"], &programs);
                let [image, source] = &texts[..] else { panic!() };
                assert_eq!(verdict(source, image), Verdict::Equal, "{name}");
                let (slots, uses) = slots(source);
                assert!(slots.len() > 1, "{name}: {slots:?}");
                for (a, b) in slots.iter().zip(slots.iter().skip(1)) {
                    // Whatever the order g++ chose, two exchanged are the
                    // same too, and one use alone never is.
                    let all = edited(source, |_, line| exchanged(line, a, b));
                    assert_ne!(all[0], source[0]);
                    assert_eq!(verdict(&all, image), Verdict::Equal, "{name}");
                    for one in 0..uses {
                        let wrong = edited(source, |n, line| {
                            if n == one { exchanged(line, a, b) } else { line.to_owned() }
                        });
                        let other = wrong[0] != source[0];
                        assert_eq!(differs(&wrong, image), other, "{name}: {a} {b} at {one}");
                    }
                }
            }
        }
    }

    /// A right image is equal with a shorter and with a longer name than the
    /// source has, also without optimisation, where g++ keeps no register.
    #[test]
    fn wp713_right_images_with_short_and_long_names_are_equal() {
        const SPACES: [&str; 2] = ["a", "a_name_that_is_longer_than_it_was"];
        let source = program("", "", SAME);
        let mut programs = vec![source.clone()];
        programs.extend(SPACES.map(|space| source.replace("legacy", space)));
        for gcc in known_gccs() {
            for standard in STANDARDS {
                for level in ["-O0", "-O2", "-O3"] {
                    let name = format!("names{standard}{level}");
                    let texts = compiled(gcc, &name, &[standard, level, "-fPIC"], &programs);
                    for (space, image) in SPACES.iter().zip(&texts[1..]) {
                        let found = verdict_in(space, &texts[0], image);
                        assert_eq!(found, Verdict::Equal, "{gcc} {name} {space}");
                    }
                }
            }
        }
    }

    /// Another program puts something else on the stack or takes it from
    /// another place.
    #[test]
    fn wp713_another_program_on_the_stack_differs() {
        let pair = "struct P { long a, b, c; };";
        let index = "long a[4]; put(a); if (a[1] == 5) return;";
        let member = "P p; put(&p.a); if (p.b == 5) return;";
        let source = |before: &str, start: &str| program(before, start, SAME);
        for (name, source, image) in [
            ("order", source("", ""), program("", "", "use(&legacy::v8); use(&legacy::v7);")),
            ("twice", source("", ""), program("", "", "use(&legacy::v7); use(&legacy::v7);")),
            ("index", source("", index), source("", &index.replace("a[1]", "a[2]"))),
            ("member", source(pair, member), source(pair, &member.replace("p.b", "p.c"))),
            ("size", source("", index), source("", &index.replace("a[4]", "a[8]"))),
            ("variable", source("", index), source("", &format!("long b; put(&b); {index}"))),
            (
                "address",
                source("", "long a = 1, b = 2; put(&a); put(&b);"),
                source("", "long a = 1, b = 2; put(&b); put(&a);"),
            ),
        ] {
            let programs =
                [source.replace("legacy", "acme"), image.replace("legacy", "acme"), source];
            let gccs = known_gccs().into_iter();
            for (gcc, standard) in gccs.flat_map(|gcc| STANDARDS.map(|standard| (gcc, standard))) {
                let name = format!("stack-{name}{standard}");
                let texts = compiled(gcc, &name, &[standard, "-O2", "-fPIC"], &programs);
                let [right, wrong, source] = &texts[..] else { panic!() };
                let slots = marked(&source[0], &source[1]);
                assert!(slots.is_ok_and(|text| text.is_some()), "{name}: no slot");
                assert_eq!(verdict(source, right), Verdict::Equal, "{name}");
                assert!(differs(source, wrong), "{name}");
            }
        }
    }
}
