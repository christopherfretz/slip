//! Groups and computed includes that the run's own edit would decide the
//! other way (`spec/verify.md` §2.1 rule (2), WP-710). The macro is used in one
//! unit and read by the header in another, so nothing else of the second unit
//! says that it changed. In a read-only header such an opener refuses its
//! reader in both worlds, whether the change turns it or not: this is why the
//! closed world does not lift the cause. In owned text the rule does not ask,
//! and the last tests pin the wrong values that this lets through.
use super::*;

const CAUSE: &str = "unsupported ownership/skipped-group-reads-owned-macro";
const Z: &str = "namespace dep { inline int z() { return 1; } }\n";

/// The headers that a build with the old name and one with the new name
/// brings in, and what follows in `dep/dep.h`. Each program has the value 5,
/// and 94 where the second header is brought in and changes one.
fn contents() -> [(&'static str, &'static str, String); 5] {
    [
        (
            "macro",
            "#undef DEP_K\n#define DEP_K 90\n",
            "#ifndef DEP_K\n#define DEP_K 1\n#endif\n\
             namespace dep { inline int z() { return DEP_K; } }\n"
                .to_owned(),
        ),
        (
            "pack",
            "#pragma pack(1)\n",
            "namespace dep {\nstruct S { char c; int i; };\n\
             inline int z() { return sizeof(S) == 8 ? 1 : 90; }\n}\n#pragma pack()\n"
                .to_owned(),
        ),
        (
            "line",
            "#define DEP_L\n",
            "#ifdef DEP_L\n#line 90\n#else\n#line 7\n#endif\n\
             namespace dep {\ninline int l(int v = __builtin_LINE()) { return v; }\n\
             inline int z() { return l() > 80 ? 90 : 1; }\n}\n"
                .to_owned(),
        ),
        // g++ alone acts on it: 94 there, 5 with clang.
        (
            "optimize",
            "#pragma GCC optimize(\"finite-math-only\")\n",
            "namespace dep { inline int z() {\n\
             volatile double d = __builtin_nan(\"\");\nreturn __builtin_isnan(d) ? 1 : 90;\n} }\n"
                .to_owned(),
        ),
        ("comment", "// Nothing.\n", Z.to_owned()),
    ]
}

/// How `dep/dep.h` asks for the header by the name in `OWN_NS`.
const HAS: &str = "#if __has_include(DEP_S(dep/x/OWN_NS.h))\n#include \"dep/on.h\"\n\
                   #else\n#include \"dep/off.h\"\n#endif\n";
const HAS_ALONE: &str = "#if __has_include(DEP_S(dep/x/OWN_NS.h))\n#include \"dep/on.h\"\n#endif\n";
const COMPUTED: &str = "#include DEP_S(dep/OWN_NS.h)\n";
const SHAPES: [(&str, &str); 3] =
    [("has-include", HAS), ("has-include-alone", HAS_ALONE), ("computed", COMPUTED)];
/// The line of the opener in `dep/dep.h`.
const LINE: u64 = 7;

/// `code/m.cpp` uses `OWN_NS`; `code/b.cpp` gives it to `dep/dep.h`, whose
/// text is `decides` and then `rest`.
fn split(decides: &str, on: &str, rest: &str) -> Program<'static> {
    let head = "#pragma once\n#ifndef OWN_NS\n#define OWN_NS none\n#endif\n\
                #define DEP_S2(x) #x\n#define DEP_S(x) DEP_S2(x)\n";
    let mut program = library("")
        .with(
            "code/m.cpp",
            "#include \"own/own.h\"\n#include \"own/hook.h\"\nint b();\n\
             inline int w() { return OWN_NS(2); }\n\
             int main() { return legacy::size(1) + b(); }\n",
        )
        .with("code/own/hook.h", "#pragma once\n#define OWN_NS legacy::size\n")
        .with(
            "code/b.cpp",
            "#include \"own/hook.h\"\n#include \"dep/dep.h\"\nint b() { return dep::z(); }\n",
        )
        .with("dep/dep.h", &format!("{head}{decides}{rest}"))
        .with("dep/dep.cpp", "int dep_unit() { return 0; }\n")
        .with("dep/x/::acme::size.h", "")
        .with("dep/on.h", on)
        .with("dep/off.h", "")
        .with("dep/legacy::size.h", "")
        .with("dep/::acme::size.h", on);
    program.library = Some(&[]);
    program.more = &["code/b.cpp"];
    program
}

impl Did {
    /// Of a read-only opener: the macro keeps its text, so no group turns.
    /// The ladders publish the rest, the other modes nothing.
    fn keeps_the_macro(&self, what: &str) {
        assert!(!self.patch.contains("+#define OWN_NS"), "{what}: {}", self.patch);
        assert!(self.before.iter().all(|&v| v == 5), "{what}: {:?}", self.before);
        if what.contains(LADDERS[0]) {
            self.has_value(what, (5, 5));
        } else {
            assert!(self.after.is_none(), "{what}: {}", self.patch);
        }
    }

    /// The run says why: the opener at `line` of `file`, with the cause and
    /// the edit that turns it, which the ladders withdraw.
    fn names_the_opener(&self, what: &str, file: &str, line: u64) {
        let said = self.summary.get("refutations").and_then(Value::as_array).unwrap();
        let named = said.iter().any(|row| {
            let causes = row.get("causes").and_then(Value::as_array).unwrap();
            // The ordinary mode blames no edit.
            let edit = row.get("site").and_then(|site| get_str(site, "path"));
            row.get("place").is_some_and(|place| {
                get_str(place, "file").is_some_and(|at| at.ends_with(file))
                    && place.get("line").and_then(Value::as_u64) == Some(line)
            }) && causes.iter().any(|cause| cause.as_str() == Some(CAUSE))
                && edit.map_or(!judged(what), |at| at.ends_with("/code/own/hook.h"))
        });
        assert!(named, "{what}: {said:?}");
    }
}

fn flips(content: &str) {
    let (name, on, rest) =
        contents().into_iter().find(|(name, ..)| *name == content).expect("a row");
    for (shape, decides) in SHAPES {
        let program = split(decides, on, &rest).full();
        program.every(&format!("flip-{name}-{shape}"), &[], |what, did| {
            did.keeps_the_macro(what);
            did.names_the_opener(what, "/dep/dep.h", LINE);
        });
        for mode in MODES {
            let what = format!("flip-{name}-{shape} open {mode:?}");
            let did =
                program.migrate(&format!("flip-{name}-{shape}"), "c++20", &[mode, OPEN].concat());
            did.keeps_the_macro(&what);
        }
    }
}

#[test]
fn an_edit_that_turns_a_group_with_a_macro_is_refused() {
    flips("macro");
}

#[test]
fn an_edit_that_turns_a_group_with_a_pack_pragma_is_refused() {
    flips("pack");
}

#[test]
fn an_edit_that_turns_a_group_that_decides_a_line_directive_is_refused() {
    flips("line");
}

#[test]
fn an_edit_that_turns_a_group_with_an_optimize_pragma_is_refused() {
    flips("optimize");
}

/// The value is 5 with the change as well. It is refused all the same: what the
/// group says is not looked at, a comment included.
#[test]
fn an_edit_that_turns_a_group_with_a_comment_alone_is_refused() {
    flips("comment");
}

/// Known cost: the twins whose opener stays as it was. No value could change,
/// and the reader is refused as well.
#[test]
fn known_cost_an_edit_that_leaves_the_outcome_of_a_group_is_refused() {
    let on = "#define DEP_L\n";
    let has = "#if __has_include(DEP_S(dep/y/OWN_NS.h))\n#include \"dep/on.h\"\n#endif\n";
    let by_level = "#define DEP_LEVEL(x) DEP_LEVEL2(x)\n#define DEP_LEVEL2(x) sizeof(#x)\n\
                    #ifdef OWN_NS\n#else\n#include \"dep/on.h\"\n#endif\n";
    for (shape, decides, line) in [("has-include", has, LINE), ("defined", by_level, LINE + 3)] {
        split(decides, on, Z).full().every(&format!("stays-{shape}"), &[], |what, did| {
            did.keeps_the_macro(what);
            did.names_the_opener(what, "/dep/dep.h", line);
            did.rests_on_the_declaration(what, 0);
        });
    }
}

/// `dep/k.h` is one file before the change and after it, found by another
/// search directory or under another spelling. What it includes in its turn,
/// and `__builtin_FILE()` in it, is not the same.
fn same_file(name: &str, program: &Program) {
    for options in [&[][..], OPEN] {
        program.every(name, options, |what, did| {
            did.keeps_the_macro(what);
            did.names_the_opener(what, "/dep/dep.h", 4);
        });
    }
}

const HEAD: &str = "#pragma once\n#define DEP_S2(x) #x\n#define DEP_S(x) DEP_S2(x)\n";

/// `dep/i/k.h` is found through the first directory before the change and
/// through the second after it, and its `#include_next` goes on from there.
#[test]
fn an_edit_that_finds_the_same_file_in_another_search_directory_is_refused() {
    let line = &contents()[2].2;
    let mut program = split("", "", "")
        .with("dep/dep.h", &format!("{HEAD}#include DEP_S(OWN_NS/../../k.h)\n{line}"))
        .with("dep/i/k.h", "#include_next <DEP_part.h>\n")
        .with("dep/i/a/legacy::size/p.h", "")
        .with("dep/i/b/::acme::size/p.h", "")
        .with("dep/i/b/DEP_part.h", "")
        .with("dep/i/c/DEP_part.h", "#define DEP_L\n");
    program.flags = [&["-I@/dep/i/a", "-I@/dep/i/b", "-I@/dep/i/c"], &[]];
    same_file("same-next", &program.full());
}

/// `dep/k.h` is the same file by two spellings, and says its own.
#[test]
fn an_edit_that_spells_the_same_file_another_way_is_refused() {
    let file = "namespace dep { inline int l(const char* f = __builtin_FILE()) {\n\
                return __builtin_strstr(f, \"legacy\") ? 1 : 90; } }\n";
    let program = split("", "", "")
        .with("dep/dep.h", &format!("{HEAD}#include DEP_S(dep/OWN_NS/../k.h)\n"))
        .with("dep/k.h", &format!("{file}namespace dep {{ inline int z() {{ return l(); }} }}\n"))
        .with("dep/legacy::size/p.h", "")
        .with("dep/::acme::size/p.h", "");
    same_file("same-spelling", &program.full());
}

/// The header is entered twice, with the group skipped and taken, and the
/// change swaps the two.
#[test]
fn an_edit_that_swaps_the_outcomes_of_two_entries_is_refused() {
    let entered = "#if __has_include(DEP_S(dep/x/DEP_ASK.h))\n#include \"dep/on.h\"\n#endif\n";
    let twice = "#define DEP_ASK OWN_NS\n#include \"dep/twice.h\"\n#undef DEP_ASK\n\
                 #define DEP_ASK DEP_NOT(OWN_NS)\n#define DEP_NOT(x) x.no\n\
                 #include \"dep/twice.h\"\n";
    let program =
        split(twice, "", Z).with("dep/twice.h", entered).with("dep/x/legacy::size.no.h", "").full();
    program.every("flip-swapped", &[], |what, did| {
        did.keeps_the_macro(what);
        did.names_the_opener(what, "/dep/twice.h", 1);
    });
}

/// The change makes the header be entered once more.
#[test]
fn an_edit_that_adds_an_entry_of_a_header_is_refused() {
    let again = "#if __has_include(DEP_S(dep/x/OWN_NS.h))\n#include \"dep/twice.h\"\n#endif\n\
                 #include \"dep/twice.h\"\n";
    let program = split(again, "", Z)
        .with("dep/twice.h", "#ifndef OWN_NS\n#include \"dep/off.h\"\n#endif\n")
        .full();
    program.every("flip-one-more", &[], |what, did| {
        did.keeps_the_macro(what);
        did.names_the_opener(what, "/dep/dep.h", LINE);
        did.names_the_opener(what, "/dep/twice.h", 1);
    });
}

/// `code/own/cond.h`, which `code/b.cpp` alone reads, says `asks` of the macro.
fn asks(asks: &str, dep: &str) -> Program<'static> {
    let line = &contents()[2].2;
    split("", "#define DEP_L\n", "")
        .with(
            "code/own/cond.h",
            &format!("#pragma once\n#define OWN_S2(x) #x\n#define OWN_S(x) OWN_S2(x)\n{asks}"),
        )
        .with(
            "code/b.cpp",
            "#include \"own/hook.h\"\n#include \"own/cond.h\"\n#include \"dep/dep.h\"\n\
             int b() { return dep::z(); }\n",
        )
        .with("dep/dep.h", &format!("#pragma once\n{dep}{line}"))
        .with("dep/k.h", "#define DEP_K\n")
        .full()
}

const IF_K: &str = "#ifdef DEP_K\n#include \"dep/on.h\"\n#endif\n";
const IF_NO_K: &str = "#ifdef DEP_K\n#else\n#include \"dep/on.h\"\n#endif\n";

/// KNOWN WRONG, in both worlds and every mode (`spec/verify.md` §2.1 rule (2),
/// "Owned text"): the opener is in owned text, `code/own/cond.h`. The change is
/// published and the program goes from 5 to 94.
fn owned_opener_is_not_seen(name: &str, program: &Program) {
    let wrong = |what: &str, did: &Did| {
        did.is_published(what, (5, 94));
        assert!(did.patch.contains("+#define OWN_NS"), "{what}: {}", did.patch);
    };
    program.every(name, &[], wrong);
    for mode in MODES {
        let what = format!("{name} open {mode:?}");
        wrong(&what, &program.migrate(name, "c++20", &[mode, OPEN].concat()));
    }
}

/// An owned group is entered only before the change, or only after it, and
/// defines the macro that the read-only header asks for. Where the macro is
/// gone, nothing in the header's after image reads an owned macro any more.
#[test]
fn known_wrong_an_edit_that_turns_an_owned_group_with_a_define_is_published() {
    let owned = "#if __has_include(OWN_S(dep/x/OWN_NS.h))\n#define DEP_K\n#endif\n";
    let after = asks(owned, IF_K);
    owned_opener_is_not_seen("owned-define-after", &after);
    let mut before = asks(owned, IF_NO_K).with("dep/x/legacy::size.h", "");
    before.files.retain(|(file, _)| *file != "dep/x/::acme::size.h");
    owned_opener_is_not_seen("owned-define-before", &before);
}

#[test]
fn known_wrong_an_edit_that_turns_an_owned_group_with_an_undef_is_published() {
    let owned = "#include \"dep/k.h\"\n#if __has_include(OWN_S(dep/x/OWN_NS.h))\n\
                 #undef DEP_K\n#endif\n";
    owned_opener_is_not_seen("owned-undef-after", &asks(owned, IF_NO_K));
    let mut before = asks(owned, IF_K).with("dep/x/legacy::size.h", "");
    before.files.retain(|(file, _)| *file != "dep/x/::acme::size.h");
    owned_opener_is_not_seen("owned-undef-before", &before);
}

/// No file that is read is read-only: the group decides owned text. The second
/// row needs no `#line`: each branch has the same function, on other lines.
#[test]
fn known_wrong_an_edit_that_turns_an_owned_group_over_owned_text_is_published() {
    let owned = "#if __has_include(OWN_S(dep/x/OWN_NS.h))\n#define DEP_L\n#endif\n";
    let z = "namespace dep { inline int z() { return __builtin_LINE() > 80 ? 1 : 90; } }\n";
    let twin = format!("#ifdef DEP_L\n{z}#else\n{}{z}#endif\n", "\n".repeat(80));
    for (name, text) in [("owned-text", &contents()[2].2), ("owned-text-twin", &twin)] {
        let program =
            asks(owned, "").with("code/own/line.h", &format!("#pragma once\n{text}")).with(
                "code/b.cpp",
                "#include \"own/hook.h\"\n#include \"own/cond.h\"\n#include \"own/line.h\"\n\
             int b() { return dep::z(); }\n",
            );
        owned_opener_is_not_seen(name, &program);
    }
}

/// The owned header includes a file by the macro's text.
#[test]
fn known_wrong_an_edit_that_turns_an_owned_computed_include_is_published() {
    let owned = "#include OWN_S(dep/OWN_NS.h)\n";
    let k = "#define DEP_K\n";
    let after = asks(owned, IF_K).with("dep/::acme::size.h", k);
    owned_opener_is_not_seen("owned-computed-after", &after);
    let before = asks(owned, IF_NO_K).with("dep/legacy::size.h", k).with("dep/::acme::size.h", "");
    owned_opener_is_not_seen("owned-computed-before", &before);
}

/// The rewritten definition is reached through the bodies of three others.
#[test]
fn known_wrong_an_edit_that_turns_an_owned_group_through_other_macros_is_published() {
    let owned = "#define OWN_A OWN_B\n#define OWN_B OWN_C\n#define OWN_C OWN_NS\n\
                 #if __has_include(OWN_S(dep/x/OWN_A.h))\n#define DEP_K\n#endif\n";
    owned_opener_is_not_seen("owned-deep", &asks(owned, IF_K));
}

/// `pop_macro` gives the rewritten definition back.
#[test]
fn known_wrong_an_edit_that_turns_an_owned_group_over_a_restored_macro_is_published() {
    let owned = "#pragma push_macro(\"OWN_NS\")\n#undef OWN_NS\n#pragma pop_macro(\"OWN_NS\")\n\
                 #if __has_include(OWN_S(dep/x/OWN_NS.h))\n#define DEP_K\n#endif\n";
    owned_opener_is_not_seen("owned-restored", &asks(owned, IF_K));
}

/// The owned groups that keep their outcome: `defined` and `#ifdef` of the
/// rewritten macro, and a name that is there for neither spelling.
#[test]
fn an_edit_that_leaves_the_outcome_of_an_owned_group_is_published() {
    let owned = "#if defined OWN_NS && __has_include(OWN_S(dep/y/OWN_NS.h))\n#define DEP_K\n\
                 #endif\n#ifdef OWN_NS\n#define OWN_HAS\n#else\n#define DEP_K\n#endif\n";
    for options in [&[][..], OPEN] {
        asks(owned, IF_K).every("owned-stays", options, |what, did| {
            // The skipped group of the library tests an owned macro that is
            // not defined, which no rule holds against the change.
            did.is_published(what, (5, 5));
            assert!(did.patch.contains("+#define OWN_NS"), "{what}: {}", did.patch);
        });
    }
}

/// A flag whose name is pasted from the namespace's. The change never turns
/// it: a macro whose body is the bare name of the namespace is held, whether
/// or not a directive reads it.
#[test]
fn a_flag_with_the_namespace_pasted_into_its_name_keeps_its_macro() {
    let owned = "#define OWN_P2(x) x##_FLAG\n#define OWN_P(x) OWN_P2(x)\n\
                 #define acme_FLAG 1\n#if OWN_P(OWN_NS)\n#define DEP_K\n#endif\n";
    let program =
        asks(owned, IF_K).with("code/own/hook.h", "#pragma once\n#define OWN_NS legacy\n").with(
            "code/m.cpp",
            "#include \"own/own.h\"\n#include \"own/hook.h\"\nint b();\n\
             inline int w() { return OWN_NS::size(2); }\n\
             int main() { return legacy::size(1) + b(); }\n",
        );
    program.every("owned-pasted", &[], |what, did| {
        did.keeps_the_macro(what);
        let units = did.summary.get("units").and_then(Value::as_array).unwrap();
        let reasons = units.iter().filter_map(|u| u.get("refusal_reasons")?.as_array()).flatten();
        let held = reasons.filter(|reason| reason.as_str() == Some("macro_body")).count();
        assert!(held > 0, "{what}: {units:?}");
    });
}
