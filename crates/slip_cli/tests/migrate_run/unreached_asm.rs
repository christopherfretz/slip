//! WP-921, `spec/landed/migrate/WP-623.md` §3. Text for the assembler takes the
//! rule of WP-623 from a reader that no edit reaches only if the text could name
//! what the move renames. Every reader here has a line that no digest decides,
//! so without the rule nothing is published.
use super::back_out;
use super::one_pass::by_digest;
use super::wp623_unedited::{Files, Judged, UNDECIDED, both_gccs, judge};

const STANDARDS: [&str; 2] = ["c++17", "c++23"];
/// `legacy::f` and `legacy::v` move in `m.cpp`, and nothing else does.
const MOVES: &str = "namespace legacy { int f() { return 7; } int v = 7; }\nint other();\n\
                     int main() { return legacy::f() + other(); }\n";

/// The program returns 7 from the sources and from the image, with each compiler.
fn keeps_its_value(run: &Judged<'_>) {
    run.post();
    run.linked(&[], &both_gccs(), |tree, code| assert_eq!(code, Ok(7), "{tree}"));
}

/// Reduced from real code: a header that is not a system header has a spin-wait.
/// It took the rule from every reader of the header, and nothing was published.
#[test]
fn wp921_a_spin_wait_in_a_header_does_not_stop_the_run() {
    let _judge = by_digest();
    let header = "#pragma once\ninline void spin() { __asm__ __volatile__(\"nop\"); }\n";
    let r = format!("#include \"spin.h\"\n{UNDECIDED}int other() {{ spin(); return 0; }}\n");
    let files: Files<'_> = &[("m.cpp", MOVES), ("spin.h", header), ("r.cpp", &r)];
    for standard in STANDARDS {
        let run = judge("wp921-spin", standard, files, &[]);
        run.published();
        assert_eq!(run.unchanged(), (1, vec!["r.cpp"]), "{standard}");
        keeps_its_value(&run);
    }
}

const LABEL: &str = "int g() asm(\"_ZN6legacy1fEv\");\nint other() { return g() - 7; }\n";

/// The program returns 7 from the sources, and the image does not link.
fn does_not_link(run: &Judged<'_>) {
    run.post();
    run.linked(&[], &both_gccs(), |tree, code| match code {
        Ok(code) => assert_eq!((tree, code), ("src", 7)),
        Err(message) => {
            assert_eq!(tree, "post", "{message}");
            assert!(message.contains("legacy::f()"), "{message}");
        }
    });
}

/// The wrong twin: the text names `legacy::f`, and the image does not link.
#[test]
fn wp921_a_label_that_names_what_moves_keeps_its_reader_judged() {
    let _back_out = back_out::back_out();
    let r = format!("{UNDECIDED}{LABEL}");
    let files: Files<'_> = &[("m.cpp", MOVES), ("r.cpp", &r)];
    for standard in STANDARDS {
        let run = judge("wp921-wrong", standard, files, &[]);
        assert_eq!(run.rejected(), ["r.cpp"], "{standard}");
        assert_eq!(run.unchanged(), (0, vec![]), "{standard}");
        does_not_link(&run);
    }
}

/// STATED LIMIT (`spec/landed/migrate/WP-623.md` §4), known wrong, not wanted
/// behaviour, and the same before WP-921: without an undecided line the digests
/// accept the same reader, which is not `unchanged`, and the image is published.
#[test]
fn known_wrong_wp921_a_decided_reader_with_a_label_that_names_what_moves() {
    let _judge = by_digest();
    let files: Files<'_> = &[("m.cpp", MOVES), ("r.cpp", LABEL)];
    for standard in STANDARDS {
        let run = judge("wp921-wrong-decided", standard, files, &[]);
        run.published();
        assert_eq!(run.unchanged(), (0, vec![]), "{standard}");
        does_not_link(&run);
    }
}

/// Where the text is written, `@` for the name in it. Each reader returns 1
/// while something has that name.
const PLACES: [(&str, &str); 6] = [
    (
        "argument",
        "#define HOLD(name) asm(\".weak \" #name \"\\n.data\\n.balign 8\\n.globl in_argument\\n\" \\\n\
         \"in_argument: .quad \" #name \"\\n.text\")\nHOLD(@);\nextern \"C\" long in_argument;\n\
         int f_argument() { return in_argument ? 1 : 0; }\n",
    ),
    (
        "raw",
        "asm(R\"(.weak @\n.data\n.balign 8\n.globl in_raw\nin_raw: .quad @\n.text)\");\n\
         extern \"C\" long in_raw;\nint f_raw() { return in_raw ? 1 : 0; }\n",
    ),
    (
        "template",
        "extern \"C\" long in_template;\ntemplate <class T> int held(T) {\n\
         asm(\".weak @\\n.pushsection .data\\n.balign 8\\n.globl in_template\\n\
         in_template: .quad @\\n.popsection\");\nreturn in_template ? 1 : 0; }\n\
         int f_template() { return held(1); }\n",
    ),
    (
        "operands",
        "extern \"C\" long in_operands;\nint f_operands() {\nint a = 1;\n\
         asm volatile(\".weak @\\n.pushsection .data\\n.balign 8\\n.globl in_operands\\n\
         in_operands: .quad @\\n.popsection\" : \"+r\"(a) : : \"memory\");\n\
         return in_operands ? a : 0; }\n",
    ),
    (
        "function",
        "__attribute__((weak)) int g() asm(\"@\");\nint f_function() { return g ? 1 : 0; }\n",
    ),
    (
        "variable",
        "extern __attribute__((weak)) int w asm(\"@\");\n\
         int f_variable() { return &w ? 1 : 0; }\n",
    ),
];

/// The main file and one reader for each place, with `name` in its text.
fn readers(name: impl Fn(&str) -> &'static str) -> (String, Vec<(String, String)>) {
    let declared: Vec<_> = PLACES.iter().map(|(n, _)| format!("int f_{n}();\n")).collect();
    let calls: Vec<_> = PLACES.iter().map(|(n, _)| format!(" + f_{n}()")).collect();
    let main =
        format!("{MOVES}{}int other() {{ return 0{}; }}\n", declared.concat(), calls.concat());
    let unit = |(n, text): &(&str, &str)| {
        (format!("{n}.cpp"), format!("{UNDECIDED}{}", text.replace('@', name(n))))
    };
    (main, PLACES.iter().map(unit).collect())
}

/// Wherever the text is, it is read: one that names what moves keeps its reader
/// judged, and the values show why; one that does not leaves it `unchanged`.
#[test]
fn wp921_the_text_counts_wherever_it_is_written() {
    let _back_out = back_out::back_out();
    let moved = |place: &str| match place {
        "variable" => "_ZN6legacy1vE",
        "raw" => "\"_ZN6legacy1fEv\"",
        _ => "_ZN6legacy1fEv",
    };
    for (tag, names, value) in
        [("moved", true, 7 + i32::try_from(PLACES.len()).unwrap()), ("other", false, 7)]
    {
        let (main, units) = readers(|place| if names { moved(place) } else { "nothing_has_it" });
        let mut files = vec![("m.cpp", &main[..])];
        files.extend(units.iter().map(|(n, text)| (&n[..], &text[..])));
        for standard in STANDARDS {
            let run = judge(&format!("wp921-places-{tag}"), standard, &files, &[]);
            let mut all: Vec<_> = units.iter().map(|u| &u.0[..]).collect();
            all.sort_unstable();
            if names {
                let mut rejected = run.rejected();
                rejected.sort_unstable();
                assert_eq!(rejected, all, "{standard}");
                assert_eq!(run.unchanged(), (0, vec![]), "{standard}");
            } else {
                run.published();
                let (unchanged, mut listed) = run.unchanged();
                listed.sort_unstable();
                assert_eq!((unchanged, listed), (all.len() as u64, all), "{standard}");
            }
            run.values((value, 7), true);
        }
    }
}

/// Found by a review: the compiler prints the operands of a statement into its
/// text, so the text can make the name of `legacy::f` with them and have no
/// `_Z`. The values show why the reader is judged: `other` returns 1 if
/// nothing has the name.
#[test]
fn wp921_a_name_that_operands_print_keeps_its_reader_judged() {
    let _back_out = back_out::back_out();
    // The constraint for the name of a function in position-independent code.
    let aarch64 = cfg!(target_arch = "aarch64");
    let symbol = if aarch64 { "S" } else { "i" };
    let one = "extern \"C\" __attribute__((visibility(\"hidden\"))) void";
    for (tag, functions, name) in [
        ("one", &["_Z"][..], "%c0N6legacy1fEv"),
        ("two", &["_", "Z"], "%c0%c1N6legacy1fEv"),
        ("prefix", &["_"], "%c0ZN6legacy1fEv"),
        ("dialect", &["_"], "%c0{Z|Z}N6legacy1fEv"),
    ] {
        // AArch64 has one dialect, and a brace is a character there.
        if aarch64 && tag == "dialect" {
            continue;
        }
        let declared: Vec<_> = functions.iter().map(|f| format!("{one} {f}() {{}}\n")).collect();
        let operands: Vec<_> = functions.iter().map(|f| format!("\"{symbol}\"({f})")).collect();
        let r = format!(
            "{UNDECIDED}{}extern \"C\" long in_r;\nint other() {{\n\
             asm(\".weak {name}\\n.pushsection .data\\n.balign 8\\n.globl in_r\\n\
             in_r: .quad {name}\\n.popsection\" : : {});\nreturn in_r ? 0 : 1; }}\n",
            declared.concat(),
            operands.join(", "),
        );
        let files: Files<'_> = &[("m.cpp", MOVES), ("r.cpp", &r)];
        for standard in STANDARDS {
            let run = judge(&format!("wp921-operands-{tag}"), standard, files, &[]);
            assert_eq!(run.rejected(), ["r.cpp"], "{tag} {standard}");
            assert_eq!(run.unchanged(), (0, vec![]), "{tag} {standard}");
            run.values((7, 8), true);
        }
    }
}
