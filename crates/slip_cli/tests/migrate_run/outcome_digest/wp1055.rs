//! WP-1055, `spec/landed/migrate/WP-1055.md`: one place of a macro's body that expansions
//! read as two entities. The programs are reduced from real code.
use super::super::emitted_images::gccs;
use super::wp982::{Run, explained, items, published, refused_beside};
use super::*;

/// The overloads of a matcher and the type of each.
const PICK: &str = "#pragma once
namespace acme { struct There {}; }
namespace legacy { namespace m {
inline int pick(int) { return 1; }
inline int pick(long) { return 2; }
using pick_Type0 = int (*)(int);
using pick_Type1 = int (*)(long);
} }\n";
const OVERLOAD: &str = "#include \"m.h\"
#define OV(name, Id) static_cast<::legacy::m::name##_Type##Id>(::legacy::m::name)\n";
/// Its body has the place that is read twice. What it calls is declared by each unit.
const CALLS: &str = "#pragma once
namespace acme { struct There {}; }
#define CALL(name, x) ::legacy::name(x)\n";

/// Runs the program at C++17 with Clang and at gnu++23 with each GCC that is there.
fn ends(run: &Run, check: impl Fn(&Ended, &Compiler, &str)) {
    let gccs = gccs("wp1055").into_iter().map(|gcc| (gcc, "gnu++23"));
    for (compiler, standard) in std::iter::once((clang(), "c++17")).chain(gccs) {
        check(&run.by(&compiler, standard, &ONLY), &compiler, standard);
    }
}

/// Every expansion asks for the same edit. It is made, and the program returns 0 before
/// and after.
fn equal(tag: &str, main: &str, more: &[(&'static str, &str)], edit: &str) {
    let tag = format!("wp1055-{tag}");
    let run = Run { tag: &tag, dep: "", main, policy: "", more };
    ends(&run, |ended, compiler, standard| {
        published(ended, compiler, standard, [0, 0]);
        assert!(ended.ran.patch.contains(edit), "{tag}: {}", ended.ran.patch);
    });
}

/// §1, program a: two overloads.
#[test]
fn wp1055_two_overloads_at_one_place_are_one_edit() {
    let main = "int main() { return OV(pick, 0)(1) + OV(pick, 1)(1L) - 3; }\n";
    let main = format!("{OVERLOAD}{main}");
    equal(
        "overloads",
        &main,
        &[("m.h", PICK)],
        "+#define OV(name, Id) static_cast<::acme::m::name##_Type##Id>(::acme::m::name)\n",
    );
}

/// §1, program b: the name comes through another macro.
#[test]
fn wp1055_two_overloads_through_two_macros_are_one_edit() {
    let main = "#define OV2(name) (OV(name, 0)(1) + OV(name, 1)(1L))
int main() { return OV2(pick) - 3; }\n";
    let main = format!("{OVERLOAD}{main}");
    equal("two-macros", &main, &[("m.h", PICK)], "(::acme::m::name)\n");
}

/// §1, program d.
#[test]
fn wp1055_a_template_and_a_function_at_one_place_are_one_edit() {
    let main = "namespace acme { struct There {}; }
namespace legacy { namespace m {
template <class T> int pick(T *) { return 1; }
inline int pick(int) { return 2; }
} }
#define CALL(name, x) ::legacy::m::name(x)
int main() { char c = 0; return CALL(pick, &c) + CALL(pick, 1) - 3; }\n";
    equal("template", main, &[], "+#define CALL(name, x) ::acme::m::name(x)\n");
}

/// §1, program e.
#[test]
fn wp1055_a_type_and_a_function_at_one_place_are_one_edit() {
    let main = "namespace acme { struct There {}; }
namespace legacy { namespace m {
struct stat { int v; };
inline int stat(int) { return 2; }
} }
#define NAME(key, name) key ::legacy::m::name
int main() { NAME(struct, stat) s{1}; return s.v + NAME(, stat)(1) - 3; }\n";
    equal("type", main, &[], "+#define NAME(key, name) key ::acme::m::name\n");
}

/// §1, program f: two units read the place, each as an entity of its own.
#[test]
fn wp1055_two_units_with_two_entities_at_one_place_are_one_edit() {
    let main = "#include \"c.h\"
namespace legacy { inline int pick(int) { return 0; } }
int main() { return CALL(pick, 1); }\n";
    let other = "#include \"c.h\"
namespace legacy { inline int pick(long) { return 2; } }
int other() { return CALL(pick, 1L); }\n";
    let more = [("c.h", CALLS), ("b.cpp", other)];
    equal("units", main, &more, "+#define CALL(name, x) ::acme::name(x)\n");
}

/// §1: the text is right for one expansion alone. In the image the other calls what the
/// destination has already, and the judge refuses it.
#[test]
fn wp1055_an_expansion_that_resolves_otherwise_is_refused() {
    let dep = "namespace acme { namespace m { inline int pick(char) { return 4; } } }\n";
    let main = "#include \"dep/dep.h\"
namespace legacy { namespace m {
inline int pick(int) { return 1; }
inline int pick(long) { return 2; }
} }
#define CALL(name, x) ::legacy::m::name(x)
int main() { return CALL(pick, 'c') + CALL(pick, 1L) - 3; }\n";
    let run = Run { tag: "wp1055-otherwise", dep, main, policy: "", more: &[] };
    ends(&run, |ended, _, _| {
        let heads = ["proof", "spelling"];
        let digest = ["proof", "digest_different"];
        assert_eq!(items(ended), [digest, heads, heads], "{}", ended.out);
        let all = [["proof", "Changed"], digest, heads, heads];
        assert_eq!(explained(ended), all, "{}", ended.out);
        assert_eq!(ended.table("refused", "different"), 1, "{}", ended.out);
    });
}

/// Two overloads that a macro names in its body.
const BODY: &str = "namespace acme { struct There {}; }
namespace legacy {
inline int pick(int) { return 1; }
inline int pick(long) { return 2; }
}
#define CALL(x) ::legacy::pick(x)\n";
/// Its body has a whole name. What it calls is declared by each unit.
const CALLS_PICK: &str = "#pragma once
namespace acme { struct There {}; }
#define CALL(x) ::legacy::pick(x)\n";
const CALLS_INT: &str = "#include \"c.h\"
namespace legacy { inline int pick(int) { return 0; } }
int other();
int main() { return CALL(1) + other(); }\n";
const CALLS_LONG: &str = "#include \"c.h\"
namespace legacy { inline int pick(long) { return 2; } }
int other() { return CALL(1L) - 2; }\n";
/// The argument is read once as each overload.
const TWO: &str = "#define TWO(name) \\
  static_cast<int (*)(int)>(name)(1) + static_cast<int (*)(long)>(name)(1L)\n";

/// §1: the name is in the body with its qualifier, and the arguments choose the overload.
#[test]
fn wp1055_two_overloads_of_a_name_in_the_body_are_one_edit() {
    let main = format!("{BODY}int main() {{ return CALL(1) + CALL(1L) - 3; }}\n");
    equal("body", &main, &[], "+#define CALL(x) ::acme::pick(x)\n");
}

/// §1: as above, and a type chooses the overload.
#[test]
fn wp1055_two_overloads_that_a_type_chooses_are_one_edit() {
    let main = "#include \"m.h\"
#define AS(t) static_cast<t>(::legacy::m::pick)
int main() { return AS(int (*)(int))(1) + AS(int (*)(long))(1L) - 3; }\n";
    let edit = "+#define AS(t) static_cast<t>(::acme::m::pick)\n";
    equal("body-type", main, &[("m.h", PICK)], edit);
}

/// §1: the whole name is an argument that is also made a string.
#[test]
fn wp1055_two_overloads_of_a_name_in_a_string_are_one_edit() {
    let twice = "#define TWO(name) check(#name, name(1) + name(1L))
int check(const char *text, int value) { return text[0] ? value : -1; }\n";
    let main =
        format!("#include \"m.h\"\n{twice}int main() {{ return TWO(::legacy::m::pick) - 3; }}\n");
    let edit = "+int main() { return TWO(::acme::m::pick) - 3; }\n";
    equal("string", &main, &[("m.h", PICK)], edit);
}

/// §1: the whole name is an argument that the macro uses twice.
#[test]
fn wp1055_two_overloads_of_a_name_in_an_argument_are_one_edit() {
    let main =
        format!("#include \"m.h\"\n{TWO}int main() {{ return TWO(::legacy::m::pick) - 3; }}\n");
    let edit = "+int main() { return TWO(::acme::m::pick) - 3; }\n";
    equal("argument", &main, &[("m.h", PICK)], edit);
}

/// §1: two units read the body of one header, and neither declares what the other calls.
#[test]
fn wp1055_two_units_of_a_name_in_the_body_are_one_edit() {
    let more = [("c.h", CALLS_PICK), ("b.cpp", CALLS_LONG)];
    equal("body-units", CALLS_INT, &more, "+#define CALL(x) ::acme::pick(x)\n");
}

/// §1: other pairs of entities at a name in a body or in an argument.
#[test]
fn wp1055_more_names_that_are_read_as_two_entities_are_one_edit() {
    let own = |of: &str| {
        format!("namespace acme {{ struct There {{}}; }}\nnamespace legacy {{ {of} }}\n")
    };
    let template = own("template <class T> int pick(T *) { return 1; } \
         inline int pick(int) { return 2; }");
    let member = own("struct S { static int pick(int) { return 1; } \
         static int pick(long) { return 2; } };");
    let three = own("inline int pick(int) { return 1; } inline int pick(long) { return 2; } \
         inline int pick(char) { return 9; }");
    let instances = own("template <class T> int size(T) { return sizeof(T) == 1 ? 1 : 2; }");
    let kinds = own("struct stat { int v; }; inline int stat(int) { return 2; }");
    let calls = "#define CALL(x) ::legacy::pick(x)\nint main() { char c = 0; (void)c; return ";
    let text = "+#define CALL(x) ::acme::pick(x)\n";
    let programs = [
        ("m-template", format!("{template}{calls}CALL(&c) + CALL(1) - 3; }}\n"), text),
        ("m-three", format!("{three}{calls}CALL(1) + CALL(1L) - 3; }}\n"), text),
        (
            "m-member",
            format!(
                "{member}#define CALL(x) ::legacy::S::pick(x)
int main() {{ return CALL(1) + CALL(1L) - 3; }}\n"
            ),
            "+#define CALL(x) ::acme::S::pick(x)\n",
        ),
        (
            "m-inner",
            format!(
                "{BODY}#define BOTH(a, b) (CALL(a) + CALL(b))
int main() {{ return BOTH(1, 1L) - 3; }}\n"
            ),
            text,
        ),
        (
            "m-instances",
            format!(
                "{instances}#define SIZE(x) ::legacy::size(x)
int main() {{ return SIZE('c') + SIZE(1L) - 3; }}\n"
            ),
            "+#define SIZE(x) ::acme::size(x)\n",
        ),
        (
            "m-kinds",
            format!(
                "{kinds}#define NAME ::legacy::stat
int main() {{ struct NAME s{{1}}; return s.v + NAME(1) - 3; }}\n"
            ),
            "+#define NAME ::acme::stat\n",
        ),
        (
            "m-using",
            format!(
                "{BODY}{TWO}namespace u {{ using ::legacy::pick; }}
int main() {{ return TWO(u::pick) + TWO(legacy::pick) - 6; }}\n"
            ),
            "TWO(acme::pick) - 6; }\n",
        ),
    ];
    for (tag, main, edit) in &programs {
        equal(tag, main, &[], edit);
    }
}

/// §1: the bytes of a file that is included twice are one place, also outside a macro.
#[test]
fn wp1055_a_file_that_is_included_twice_has_one_edit() {
    let main = format!(
        "{BODY}#undef CALL
#define ONE(f, t) inline int f(t x) {{
ONE(a, int)
#include \"x.inc\"
}}
ONE(b, long)
#include \"x.inc\"
}}
int main() {{ return a(1) + b(1L) - 3; }}\n"
    );
    let more = [("x.inc", "return ::legacy::pick(x);\n")];
    equal("included-twice", &main, &more, "+return ::acme::pick(x);\n");
}

/// §1: a type that is an alias for one unit and a class for the other.
#[test]
fn wp1055_an_alias_and_a_class_in_two_units_are_one_edit() {
    let header = "#pragma once
namespace acme { struct There {}; }
namespace legacy {
#ifdef ALIAS
using T = int;
#else
struct T { int v; };
#endif
}
#define TYPE ::legacy::T\n";
    let main = "#include \"c.h\"
int other();
int main() { TYPE t{1}; return t.v + other() - 3; }\n";
    let other = "#define ALIAS
#include \"c.h\"
int other() { TYPE t{2}; return t; }\n";
    let more = [("c.h", header), ("b.cpp", other)];
    equal("alias", main, &more, "+#define TYPE ::acme::T\n");
}

/// §1: a call in a header function, in a string too, that is another function for each unit.
#[test]
fn wp1055_two_units_of_a_call_in_a_header_function_are_one_edit() {
    let header = "#pragma once
namespace acme { struct There {}; }
int check(const char *text, int value);
#define EXPECT(V) check(#V, V)
namespace legacy {
#ifdef ALT
inline int take(long) { return 4; }
#else
inline int take(int) { return 3; }
#endif
}
static inline int all() { return EXPECT(::legacy::take(1)); }\n";
    let main = "#include \"t.h\"
int other();
int check(const char *text, int value) { return text[0] ? value : -1; }
int main() { return all() + other() - 7; }\n";
    let other = "#define ALT\n#include \"t.h\"\nint other() { return all(); }\n";
    let edit = "+static inline int all() { return EXPECT(::acme::take(1)); }\n";
    equal("header-function", main, &[("t.h", header), ("b.cpp", other)], edit);
}

/// §1: the counterpart. The edit is one, and in the image an expansion calls what the
/// destination has already. Its reader is refused and nothing is published.
#[test]
fn wp1055_an_equal_edit_that_resolves_otherwise_is_refused() {
    let main = format!(
        "#include \"dep/dep.h\"\n{BODY}int main() {{ return CALL('c') + CALL(1L) - 3; }}\n"
    );
    let dep = "namespace acme { inline int pick(char) { return 4; } }\n";
    let run = Run { tag: "wp1055-body-otherwise", dep, main: &main, policy: "", more: &[] };
    ends(&run, |ended, _, _| {
        refused_beside(ended, &ONLY, &["Changed"]);
        assert_eq!(ended.table("refused", "different"), 1, "{}", ended.out);
    });
    // One of two units sees an overload of the destination that is better for its call.
    let other = "#include \"c.h\"
#include \"dep/dep.h\"
namespace legacy { inline int pick(int) { return 2; } }
int other() { return CALL(1L) - 2; }\n";
    let dep = "namespace acme { inline int pick(long) { return 4; } }\n";
    let more = [("c.h", CALLS_PICK), ("b.cpp", other)];
    let main = CALLS_INT.replace("pick(int)", "pick(char)");
    let run = Run { tag: "wp1055-units-otherwise", dep, main: &main, policy: "", more: &more };
    ends(&run, |ended, _, _| {
        assert_eq!(items(ended), [["proof", "Changed"]], "{}", ended.out);
        assert_eq!(ended.table("refused", "different"), 1, "{}", ended.out);
    });
}

/// The place of `item` in the sources: file, line and column.
fn place(ended: &Ended, item: &Value) -> String {
    let at = get_field(item, "place").unwrap();
    let src = ended.ran.root.join("src").display().to_string() + "/";
    let file = get_str(at, "file").unwrap_or_else(|| panic!("no place: {item:?}"));
    let number = |key| get_u64(at, key).unwrap_or_else(|| panic!("no {key}: {item:?}"));
    format!("{}:{}:{}", file.strip_prefix(&src).unwrap(), number("line"), number("column"))
}

/// What an item says of a place that is read as two entities.
struct Clash<'a> {
    at: &'a str,
    /// Each entity with the text that it needs and whether that is an edit.
    texts: [(&'a str, &'a str, bool); 2],
    /// The readers that are refused, accepted, and that read the place.
    readers: [u64; 3],
    /// The `stay` line that lifts it.
    step: &'a str,
}

/// The run ends with its list. The first item is the place, the root of all that its
/// readers say. The place keeps its text.
fn clash(run: &Run, want: &Clash) {
    ends(run, |ended, _, _| {
        assert_eq!(ended.code, 1, "{}", ended.out);
        assert!(ended.out.contains("(conflicts)"), "{}", ended.out);
        assert!(!ended.out.contains("pass_abandoned"), "{}", ended.out);
        let list = ended.conflicts.as_ref().unwrap();
        let all = rows(list, "items");
        let [item, after @ ..] = all else { panic!("{list:?}") };
        let said = ["class", "kind", "label"].map(|key| get_str(item, key).unwrap());
        assert_eq!(said, ["spelling", "place_read_two_ways", "gap"]);
        assert_eq!(place(ended, item), want.at);
        let mut texts: Vec<_> = rows(item, "texts")
            .iter()
            .map(|of| {
                let edit = matches!(get_field(of, "edit"), Some(Value::Bool(true)));
                (get_str(of, "entity").unwrap(), get_str(of, "text").unwrap(), edit)
            })
            .collect();
        texts.sort_unstable();
        assert_eq!(texts, want.texts);
        let entities = rows(item, "entities").iter();
        let mut entities: Vec<_> = entities.map(|of| get_str(of, "name").unwrap()).collect();
        entities.sort_unstable();
        assert_eq!(entities, want.texts.map(|(name, ..)| name));
        let refused = get_u64(get_field(item, "readers").unwrap(), "count").unwrap();
        let accepted = get_u64(get_field(list, "readers").unwrap(), "accepted").unwrap();
        assert_eq!([refused, accepted, get_u64(item, "read_by").unwrap()], want.readers);
        let steps: Vec<_> =
            rows(item, "resolutions").iter().map(|step| get_str(step, "line").unwrap()).collect();
        assert_eq!(steps, [want.step]);
        assert!(!after.is_empty(), "{list:?}");
        for other in after {
            assert_eq!(get_str(other, "after"), get_str(item, "id"), "{other:?}");
        }
    });
}

/// §2, program c: the name that stays is in a file that the run does not own.
#[test]
fn wp1055_a_place_read_as_a_name_of_a_read_only_file_is_a_list_item() {
    let dep = "namespace acme { struct There {}; }
namespace legacy { inline int b() { return 2; } }\n";
    let main = "#include \"dep/dep.h\"
namespace legacy { inline int a() { return 1; } }
#define CALL(name) ::legacy::name()
int main() { return CALL(a) + CALL(b) - 3; }\n";
    let run = Run { tag: "wp1055-read-only", dep, main, policy: "", more: &[] };
    let texts = [("legacy::a()", "::acme", true), ("legacy::b()", "::legacy", false)];
    clash(&run, &Clash { at: "m.cpp:3:20", texts, readers: [1, 0, 1], step: "stay legacy::a()" });
}

/// §2: one of two overloads stays. The planner has no text for it but the one that is
/// there.
#[test]
fn wp1055_an_overload_that_stays_is_a_list_item() {
    let main = "int main() { return OV(pick, 0)(1) + OV(pick, 1)(1L) - 3; }\n";
    let main = format!("{OVERLOAD}{main}");
    let policy = "stay legacy::m::pick(long)\n";
    let run = Run { tag: "wp1055-stays", dep: "", main: &main, policy, more: &[("m.h", PICK)] };
    let texts = [
        ("legacy::m::pick(int)", "::acme::m", true),
        ("legacy::m::pick(long)", "::legacy::m", false),
    ];
    clash(
        &run,
        &Clash { at: "m.cpp:2:64", texts, readers: [1, 0, 1], step: "stay legacy::m::pick(int)" },
    );
}

/// §2, program f: each unit reads the place once. The one whose name stays is accepted.
#[test]
fn wp1055_two_units_that_need_different_text_are_a_list_item() {
    let main = "#include \"c.h\"
namespace legacy { inline int pick(int) { return 0; } }
int main() { return CALL(pick, 1); }\n";
    let other = "#include \"c.h\"
namespace legacy { inline int pick(long) { return 2; } }
int other() { return CALL(pick, 1L); }\n";
    let more = [("c.h", CALLS), ("b.cpp", other)];
    let policy = "stay legacy::pick(long)\n";
    let run = Run { tag: "wp1055-two-units", dep: "", main, policy, more: &more };
    let texts = [("legacy::pick(int)", "::acme", true), ("legacy::pick(long)", "::legacy", false)];
    let step = "stay legacy::pick(int)";
    clash(&run, &Clash { at: "c.h:3:23", texts, readers: [1, 1, 2], step });
}

/// §2: the whole name is in the body, and one of its two overloads stays.
#[test]
fn wp1055_an_overload_of_a_name_in_the_body_that_stays_is_a_list_item() {
    let main = format!("{BODY}int main() {{ return CALL(1) + CALL(1L) - 3; }}\n");
    let policy = "stay legacy::pick(long)\n";
    let run = Run { tag: "wp1055-body-stays", dep: "", main: &main, policy, more: &[] };
    clash(&run, &Clash { at: "m.cpp:6:17", readers: [1, 0, 1], ..PICK_STAYS });
}

/// §2: as above, for a name that is not rooted and for one behind a second macro.
#[test]
fn wp1055_more_names_in_a_body_of_which_one_stays_are_list_items() {
    let two = "int main() { return CALL(1) + CALL(1L) - 3; }\n";
    let policy = "stay legacy::pick(long)\n";
    let not_rooted = BODY.replace("::legacy::pick(x)", "legacy::pick(x)");
    let texts =
        [("legacy::pick(int)", "acme::pick", true), ("legacy::pick(long)", "legacy::pick", false)];
    let run = Run {
        tag: "wp1055-body-not-rooted",
        dep: "",
        main: &(not_rooted + two),
        policy,
        more: &[],
    };
    clash(&run, &Clash { at: "m.cpp:6:17", texts, readers: [1, 0, 1], ..PICK_STAYS });
    let behind = BODY.replace("CALL(x)", "INNER(x)") + "#define CALL(x) INNER(x)\n" + two;
    let run = Run { tag: "wp1055-body-behind", dep: "", main: &behind, policy, more: &[] };
    clash(&run, &Clash { at: "m.cpp:6:18", readers: [1, 0, 1], ..PICK_STAYS });
}

/// §2: the same for two units. The one whose name stays is accepted.
#[test]
fn wp1055_two_units_that_need_different_text_in_the_body_are_a_list_item() {
    let more = [("c.h", CALLS_PICK), ("b.cpp", CALLS_LONG)];
    let policy = "stay legacy::pick(long)\n";
    let run = Run { tag: "wp1055-body-units-stay", dep: "", main: CALLS_INT, policy, more: &more };
    clash(&run, &Clash { at: "c.h:3:17", readers: [1, 1, 2], ..PICK_STAYS });
}

/// `CALL` in [`BODY`] and in [`CALLS_PICK`], where `pick(long)` stays.
const PICK_STAYS: Clash<'_> = Clash {
    at: "",
    texts: [
        ("legacy::pick(int)", "::acme::pick", true),
        ("legacy::pick(long)", "::legacy::pick", false),
    ],
    readers: [0; 3],
    step: "stay legacy::pick(int)",
};

/// §2: the whole name is in an argument that the macro uses twice.
#[test]
fn wp1055_an_argument_read_as_two_entities_is_a_list_item() {
    let main = "#include \"m.h\"
#define TWO(name) static_cast<int (*)(int)>(name)(1) + static_cast<int (*)(long)>(name)(1L)
int main() { return TWO(::legacy::m::pick) - 3; }\n";
    let policy = "stay legacy::m::pick(long)\n";
    let run = Run { tag: "wp1055-argument", dep: "", main, policy, more: &[("m.h", PICK)] };
    let texts = [
        ("legacy::m::pick(int)", "::acme::m::pick", true),
        ("legacy::m::pick(long)", "::legacy::m::pick", false),
    ];
    clash(
        &run,
        &Clash { at: "m.cpp:3:25", texts, readers: [1, 0, 1], step: "stay legacy::m::pick(int)" },
    );
}

/// Where the old name still finds what moved: a file that is not edited looks into the
/// destination from the old namespace.
const LOOKS_THERE: &str = "namespace acme { struct There {}; }
namespace legacy { using namespace acme; inline int b(int x) { return x; } }
inline void fail(const char *) {}\n";

/// The item of each place that is read in two ways: the place, the readers that it blocks
/// and those that read it.
fn places(ended: &Ended) -> Vec<(String, u64, u64)> {
    let items = rows(ended.conflicts.as_ref().unwrap(), "items").iter();
    let items = items.filter(|item| get_str(item, "kind") == Some("place_read_two_ways"));
    let count = |item| get_u64(get_field(item, "readers").unwrap(), "count").unwrap();
    let mut places: Vec<_> = items
        .map(|item| (place(ended, item), count(item), get_u64(item, "read_by").unwrap()))
        .collect();
    places.sort_unstable();
    places
}

/// §2: a reader that needs the edit and is right without it is accepted. The item is only
/// for the other.
#[test]
fn wp1055_a_reader_that_is_right_without_the_edit_is_not_in_the_item() {
    let main = "#include \"c.h\"
namespace legacy { inline int pick(int) { return 0; } }
int main() { return CALL(pick, 1); }\n";
    let stays = "#include \"c.h\"
namespace legacy { inline int pick(long) { return 2; } }
int stays() { return CALL(pick, 1L); }\n";
    let finds = "#include \"c.h\"
#include \"dep/dep.h\"
namespace legacy { inline int pick(int) { return 0; } }
int finds() { return CALL(pick, 1); }\n";
    let more = [("c.h", CALLS), ("b.cpp", stays), ("d.cpp", finds)];
    let policy = "stay legacy::pick(long)\n";
    let dep = LOOKS_THERE.replace("struct There {};", "");
    let run = Run { tag: "wp1055-finds", dep: &dep, main, policy, more: &more };
    let texts = [("legacy::pick(int)", "::acme", true), ("legacy::pick(long)", "::legacy", false)];
    let step = "stay legacy::pick(int)";
    clash(&run, &Clash { at: "c.h:3:23", texts, readers: [1, 2, 3], step });
}

/// §2: a reader whose name stays is refused for a place of its own. The place that it only
/// reads does not block it.
#[test]
fn wp1055_a_reader_has_the_places_whose_edit_it_needs() {
    let main = "#include \"c.h\"
namespace legacy { inline int pick(int) { return 0; } }
int main() { return CALL(pick, 1); }\n";
    let other = "#include \"c.h\"
namespace legacy { inline int pick(long) { return 2; } inline int more(int) { return 1; } }
#define OWN(name, x) ::legacy::name(x)
int other() { return CALL(pick, 1L) + OWN(pick, 1L) + OWN(more, 1); }\n";
    let more = [("c.h", CALLS), ("b.cpp", other)];
    let policy = "stay legacy::pick(long)\n";
    let run = Run { tag: "wp1055-own", dep: "", main, policy, more: &more };
    ends(&run, |ended, _, _| {
        let want = [("b.cpp:3:22".to_owned(), 1, 1), ("c.h:3:23".to_owned(), 1, 2)];
        assert_eq!(places(ended), want, "{}", ended.out);
    });
}

/// §2: the clash is no finding, so the line that accepts all findings of its reader
/// accepts the reader.
#[test]
fn wp1055_a_waiver_need_not_name_the_clash() {
    let main = "#include \"dep/dep.h\"
namespace legacy { inline int a(int x) { if (x) fail(__PRETTY_FUNCTION__); return x; } }
#define CALL(name, x) ::legacy::name(x)
int main() { return CALL(a, 0) + CALL(b, 2) - 2; }\n";
    let run = Run { tag: "wp1055-waived", dep: LOOKS_THERE, main, policy: "", more: &[] };
    ends(&run, |ended, _, _| {
        assert_eq!(places(ended), [("m.cpp:3:23".to_owned(), 1, 1)], "{}", ended.out);
        let want = [["change/name_text", "name_text"], ["spelling", "place_read_two_ways"]];
        assert_eq!(items(ended), want, "{}", ended.out);
    });
    let run = Run { policy: "waive-class name-text \"names in the log only\"\n", ..run };
    ends(&run, |ended, compiler, standard| published(ended, compiler, standard, [0, 0]));
}
