//! WP-978, `spec/landed/migrate/WP-978.md` §1: the front end's verdicts are taken as
//! they are. The order of the declarations, the rows of one side, and visibility.
use super::*;
use crate::emitted_images::gccs;

const STANDARDS: [&str; 2] = ["c++17", "gnu++23"];
/// Stands for `-c` in the commands.
const HIDDEN: &str = "\"-fvisibility=hidden\",\"-c\"";
/// Each file reads `API` as the attribute, unless the command says what it is.
const API: &str = "#pragma once
#ifndef API
#define API __attribute__((visibility(\"default\")))
#endif
";
const USED_IN: [(&str, &str); 2] = [
    (
        "m.cpp",
        "#include \"lib.h\"
int legacy::S::n = 3;
int other();
int main() { return legacy::S::n + legacy::f() + other() + acme::there() - 11; }\n",
    ),
    ("other.cpp", "#include \"lib.h\"\nint other() { return legacy::S::n + legacy::f() - 4; }\n"),
];
/// A class with a static data member and an inline function with a static local, in a
/// namespace with an attribute. That of the destination has the same.
const SHAPE: &str = "namespace acme API { inline int there() { return 0; } }
namespace legacy API {
struct S { static int n; int v; };
inline int f() { static int c = 3; return ++c; }
}\n";

/// `lib.h` and the two files that read it.
fn shape(tag: &str, policy: &'static str, lib: &str) -> Case {
    Case::with_policy(tag, policy, &[&[("lib.h", lib)], &USED_IN[..]].concat())
}

/// The rows that live in neither unit and are unequal: the readers that have one, then
/// how many are different, added and removed.
fn not_live(ended: &Ended) -> [u64; 4] {
    let counts = get_field(&ended.ran.summary, "digest_rows_not_live_unequal").unwrap();
    ["readers", "different", "added", "removed"].map(|key| get_u64(counts, key).unwrap())
}

/// With `-fvisibility=hidden` the attribute of the namespace is all that exports what is
/// in it. The renamed block has it still: each compiler emits the same, and the digest is
/// equal for both files.
#[test]
fn wp978_a_namespace_with_a_visibility_moves_with_it() {
    let mut compilers = gccs("a namespace with a visibility");
    compilers.push(clang());
    let options = [&JUDGED[..], &FIRST, &[CROSS]].concat();
    for (compiler, standard) in
        compilers.iter().flat_map(|of| STANDARDS.map(|standard| (of, standard)))
    {
        let case = shape("wp978-visible", "", &format!("{API}{SHAPE}"));
        let (code, out, ran) = case.run_beside(compiler, standard, &options, HIDDEN, &[]);
        assert_eq!(code, 0, "{}: {out}", ran.at);
        moved(&ran, compiler, standard, [0, 0]);
        assert!(ran.patch.contains("\n+namespace acme API {\n"), "{}: {}", ran.at, ran.patch);
        let count = |key| get_u64(&ran.summary, key);
        assert_eq!(count("decided_by_digest"), Some(2), "{}", ran.at);
        // The compiler was asked about both.
        assert_eq!(count("front_end_reading_only"), Some(0), "{}", ran.at);
    }
}

/// A program in `dir` that is Clang, and defines `API` as nothing where it compiles the
/// image.
fn without_api_in_the_image(dir: &Path) -> String {
    use std::os::unix::fs::PermissionsExt;
    let program = dir.join("clang++-19");
    let clang = clang().path.display().to_string();
    let text = format!(
        "#!/bin/sh\ncase \"$PWD\" in */emitted/image/*) exec {clang} -DAPI= \"$@\";; esac\n\
         exec {clang} \"$@\"\n"
    );
    fs::write(&program, text).unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    program.display().to_string()
}

/// The same run, but the compiler reads the image without the attribute. No plan of Slip
/// does that. The compiled comparison sees that a visibility is another one, and nothing
/// is published. What the front end says of such an image is in `slip_refactor`'s
/// `wp978_another_visibility_is_not_equal`.
#[test]
fn wp978_compiled_code_with_another_visibility_is_not_published() {
    let options = [&FIRST[..], &[CROSS]].concat();
    for standard in STANDARDS {
        let case = shape("wp978-lost", "", &format!("{API}{SHAPE}"));
        let ended = run_at("lost", &case, without_api_in_the_image, &options, (standard, HIDDEN));
        assert_eq!((ended.code, &*ended.ran.patch), (1, ""), "{standard}: {}", ended.out);
        let items = rows(ended.conflicts.as_ref().unwrap(), "items");
        assert!(!items.is_empty(), "{standard}: {}", ended.out);
        for item in items {
            assert_eq!(what(item), ["proof", "digest_disagrees"], "{standard}: {item:?}");
        }
        let message = get_str(&items[0], "message").unwrap();
        assert!(message.contains("compiled code differs"), "{standard}: {message}");
        assert!(message.contains("`.hidden "), "{standard}: {message}");
    }
}

/// A block is split by closing it and opening it again, and the second opening has only a
/// name. So a block with an attribute is not split: what is in it stays with the function
/// that the policy keeps, and no visibility changes. The same holds for a header with a
/// macro, also with one that is empty for the front end and an attribute for another
/// compiler. Without either the block is split.
#[test]
fn wp978_a_block_with_a_visibility_is_not_split() {
    let of_gcc = "#pragma once
#if __GNUC__ >= 13
#define API __attribute__((visibility(\"default\")))
#else
#define API
#endif
";
    let split = SHAPE.replace("inline int f()", "inline int stays() { return 0; }\ninline int f()");
    let options = [&JUDGED[..], &FIRST, &[CROSS]].concat();
    let written = split.replace("API", "__attribute__((visibility(\"default\")))");
    for standard in STANDARDS {
        for (tag, lib, moves) in [
            ("wp978-split", format!("{API}{split}"), false),
            ("wp978-split-written", format!("#pragma once\n{written}"), false),
            ("wp978-split-gcc", format!("{of_gcc}{split}"), false),
            ("wp978-split-plain", format!("#pragma once\n{}", split.replace(" API", "")), true),
        ] {
            let case = shape(tag, "stay legacy::stays()\n", &lib);
            let (code, out, ran) = case.run_beside(&clang(), standard, &options, HIDDEN, &[]);
            assert_eq!(code, 0, "{}: {out}", ran.at);
            assert_eq!(!ran.patch.is_empty(), moves, "{}: {}", ran.at, ran.patch);
        }
    }
}

/// An explicit instantiation is emitted before the block around it. The image has that
/// block in two, with the function that stays between them: `g<int>` comes after it now.
/// The front end does not call that equal, and its words are in the list.
#[test]
fn wp978_another_order_of_the_declarations_is_unknown() {
    const ORDER: &str = "image: NotCovered(order of declarations changed)";
    let main = "namespace legacy {
int stays() { static int a = 1; return a++; }
template <class T> T g(T v) { static T b = 2; return b++ + v; }
template int g<int>(int);
}
int main() { return legacy::g(0) + legacy::stays() - 3; }\n";
    let case = Case::with_policy("wp978-order", "stay legacy::stays()\n", &[("m.cpp", main)]);
    let ended = without_a_compiler("order-only", &case, &ONLY);
    let item = ended.refused();
    assert_eq!(what(item), ["proof", "digest_unknown"], "{item:?}");
    let message = get_str(item, "message").unwrap();
    assert!(message.contains(ORDER), "{message}");
    assert_eq!((ended.reasons(), ended.table("accepted", "unknown")), (vec![ORDER], 1));

    // With `first` the reader goes to its compiler.
    let by = |_: &Path| clang().path.display().to_string();
    let ended = run_by("order-first", &case, by, &FIRST);
    ended.published();
    assert_eq!((ended.reasons(), ended.count("decided_by_digest")), (vec![ORDER], Some(0)));
}

/// `held<N>` is another specialization in the image, as `N` is the length of a text with
/// the name of the namespace. The unit that uses `legacy::g` has a live row on each side
/// that the other has not: they are no pair, and the reader is not equal. In the unit that
/// only reads the header neither is live. Its digest is equal, and the summary has both.
#[test]
fn wp978_an_entity_of_the_image_alone_decides_where_it_is_live() {
    let lib = "#pragma once
template <int N> int held() { static int v = N; return v++ * 0; }
namespace legacy {
inline int g() { return held<sizeof(__PRETTY_FUNCTION__)>(); }
inline int h() { return 0; }
}\n";
    let main = "#include \"lib.h\"\nint other();\nint main() { return legacy::h() + other(); }\n";
    let other = "#include \"lib.h\"\nint other() { return legacy::g(); }\n";
    let files = [("lib.h", lib), ("m.cpp", main), ("other.cpp", other)];
    let ended = without_a_compiler("added", &Case::new("wp978-added", &files), &ONLY);
    assert_eq!((ended.code, &*ended.ran.patch), (1, ""), "{}", ended.out);
    assert_eq!((ended.table("refused", "equal"), ended.table("refused", "different")), (1, 1));
    assert_eq!(not_live(&ended), [1, 0, 1, 1]);
}

/// One row of the unit is unknown, and another one, which stands before it in the unit, is
/// equal in core. The item's message has the reason, with its side.
#[test]
fn wp978_the_message_of_an_unknown_has_the_reason_of_its_row() {
    let main = "namespace acme { inline int there() { return 0; } }
namespace legacy {
template <class T> int g() { if constexpr (__builtin_strlen(__PRETTY_FUNCTION__) > 30) return 1; else return 0; }
int h() { return 5; }
int __attribute__((alias(\"_ZN6legacy1hEv\"))) ag();
}
int main() { return legacy::g<int>() + legacy::ag() + acme::there(); }\n";
    let ended = without_a_compiler("reason", &program("wp978-reason", main), &ONLY);
    let item = ended.refused();
    assert_eq!(what(item), ["proof", "digest_unknown"], "{item:?}");
    let verdicts: Vec<_> = rows(get_field(item, "evidence").unwrap(), "digest")
        .iter()
        .map(|row| get_str(row, "verdict").unwrap())
        .collect();
    assert_eq!(verdicts, ["unknown", "equal_in_core"], "{item:?}");
    let message = get_str(item, "message").unwrap();
    assert!(message.contains("image: SymbolNameString"), "{message}");
}

/// The symbol name of an entity that moves, written as text: an asm label, `asm` at
/// namespace scope, `asm` in a function, and the target of an `alias`. The text is the
/// same in the image, and the symbol is not. With the label the image returns 2 and not 0.
///
/// The front end answers `unknown` for the row that has the text, or for the unit
/// (`SymbolNameString`). The records accept the reader, and nothing is published all the
/// same: with `only` the digest is an item of the list, and with `first` and `off` the
/// compiler is asked and the image refused.
///
/// The row of a function with such an `asm` says nothing of what the function names. So
/// `alias_v`, which only `main` names, is a row of the image alone, and the unit is
/// `different`. The reason is there too.
#[test]
fn wp978_a_symbol_name_in_text_is_unknown() {
    const ANOTHER: &str = "what the compiler emits cannot be compared: the symbol is one entity in \
                           the source and another in the image, first at `_ZN6legacy1";
    const REJECTED: [&str; 2] = ["proof", "compiled/image_rejected"];
    const UNKNOWN: [&str; 2] = ["proof", "digest_unknown"];
    let label = "namespace acme { inline int there() { return 0; } }
namespace legacy { int g() { return 5; } }
extern __attribute__((weak)) int ref() asm(\"_ZN6legacy1gEv\");
int main() { return (ref ? ref() : 7) - 5 + acme::there(); }\n";
    let block = "namespace acme { inline int there() { return 0; } }
namespace legacy { int v = 3; }
extern \"C\" int alias_v;
asm(\".globl alias_v\\n.set alias_v, _ZN6legacy1vE\\n\");
int main() { return alias_v - 3 + acme::there(); }\n";
    // The block is in a header, so nothing in `m.cpp` changes its place.
    let lib = "#pragma once\nnamespace legacy { int v = 3; }\n";
    let inside = "#include \"lib.h\"
extern \"C\" int alias_v;
int main() {
  asm(\".globl alias_v\\n.set alias_v, _ZN6legacy1vE\\n\");
  return alias_v - 3;
}\n";
    let alias = "namespace acme { inline int there() { return 0; } }
namespace legacy { int h() { return 1; } }
int __attribute__((alias(\"_ZN6legacy1hEv\"))) ag();
int main() { return ag() - 1 + acme::there(); }\n";
    let by = |_: &Path| clang().path.display().to_string();
    // The side of the text, the verdict on the unit, and what `only` says of it.
    for (tag, files, side, verdict, said) in [
        (
            "label",
            vec![("m.cpp", label)],
            "source",
            "unknown",
            "1 live row(s) are not equal, first declared `ref()` unknown: source: SymbolNameString",
        ),
        ("block", vec![("m.cpp", block)], "source", "unknown", "source: SymbolNameString"),
        (
            "inside",
            vec![("lib.h", lib), ("m.cpp", inside)],
            "source",
            "different",
            "2 live row(s) are not equal, first declared `alias_v` added; the records accept this reader",
        ),
        (
            "alias",
            vec![("m.cpp", alias)],
            "image",
            "unknown",
            "1 live row(s) are not equal, first function `ag()` unknown: image: SymbolNameString",
        ),
    ] {
        let case = Case::new(&format!("wp978-text-{tag}"), &files);
        let reason = format!("{side}: SymbolNameString");
        let only = run_by(&format!("text-{tag}-only"), &case, by, &ONLY);
        let item = only.refused();
        assert_eq!(what(item), ["proof", &format!("digest_{verdict}")], "{tag}: {item:?}");
        assert_eq!(get_str(item, "label"), Some("gap"), "{tag}: {item:?}");
        let message = format!("the outcome digest is {verdict}: {said}");
        assert_eq!(get_str(item, "message"), Some(&*message), "{tag}");
        assert_eq!((only.reasons(), only.table("accepted", verdict)), (vec![&*reason], 1), "{tag}");

        let cross = [&FIRST[..], &[CROSS]].concat();
        for (how, options) in [("first", &FIRST[..]), ("cross", &cross), ("off", &[])] {
            let ended = run_by(&format!("text-{tag}-{how}"), &case, by, options);
            let at = format!("{tag}, {how}: {}", ended.out);
            assert_eq!((ended.code, &*ended.ran.patch), (1, ""), "{at}");
            let items = rows(ended.conflicts.as_ref().unwrap(), "items");
            let kinds: Vec<_> = items.iter().map(what).collect();
            if tag == "alias" {
                assert_eq!(kinds, [REJECTED], "{at}");
            } else {
                // No row has the text of the block, so its reason is an item of its own.
                let of_unit = tag == "block" && how != "off";
                let before = if of_unit { &[UNKNOWN][..] } else { &[] };
                assert_eq!(kinds, [before, &[["proof", "compiled"]]].concat(), "{at}");
                let message = get_str(items.last().unwrap(), "message").unwrap();
                assert!(message.starts_with(ANOTHER), "{at}");
            }
            if how != "off" {
                assert_eq!(ended.reasons(), [&*reason], "{at}");
                assert_eq!(ended.count("decided_by_digest"), Some(0), "{at}");
            }
        }
    }
}
