//! WP-1123 (`spec/landed/migrate/WP-1123.md`). What a read-only macro writes for one file
//! alone goes with the units that name it: where they all move it moves, where they stay
//! it stays, and where some do each the call is an item and nothing is published.
use super::conflict_list::{at, items, what};
use super::conflict_resolutions::file;
use super::wp438_judge::run_to_end;
use super::wp463_ladders::rows;
use super::wp636_stays::same_value;
use super::*;

const TOPIC: &str = r"#pragma once
#define SET_TOPIC(NAME)                                \
namespace {                                            \
static const char* topic_slot(int) { return NAME; }    \
enum { TOPIC_SLOT_ = 0 };                              \
}
#define TOPIC() topic_slot(TOPIC_SLOT_)
";
/// The same with a `static` function alone, and no unnamed namespace.
const STATIC: &str = r"#pragma once
#define SET_TOPIC(NAME) static const char* topic_slot(int) { return NAME; }
#define TOPIC() topic_slot(0)
";
const UTIL: &str = "#pragma once
namespace legacy { namespace proj { namespace rx {
struct Util { static int read(); };
} } }
";
const OTHER: &str = "#pragma once
namespace legacy { namespace proj { namespace other {
inline int one() { return 1; }
} } }
";
const MAIN: &str = r#"#include "dep/topic.h"
#include "util.h"
#include "other.h"
namespace legacy { namespace proj { namespace rx {
SET_TOPIC("UTIL")
int Util::read() { return (TOPIC()[0] == 'U' ? 1 : 0) - legacy::proj::other::one(); }
} } }
int main() { return legacy::proj::rx::Util::read(); }
"#;
/// A second user of the macro's declarations, for which nothing says that it stays.
const PEEK: &str = "int peek() { return TOPIC()[0] == 'U' ? 0 : 1; }\n";
const STAY: &str = "stay legacy::proj::rx::Util\n";
const STAY_PEEK: &str = "stay legacy::proj::rx::peek()";

const SLOT: &str = "legacy::proj::rx::(anonymous namespace)::topic_slot(int)";
const ENUM: &str = "legacy::proj::rx::(anonymous namespace)::(anonymous enum)";
const LOCAL: &str = "S7:macro_local";
const KEPT: &str = "S7:macro_local_user";
const HELD: (&str, &str) = ("legacy::proj::rx::Util", "S3:policy");

/// The patch of `MAIN` where all of `rx` stays.
const OTHER_MOVES: &str = r#"--- m.cpp
+++ m.cpp
@@ -4,6 +4,6 @@
 #include "other.h"
 namespace legacy { namespace proj { namespace rx {
 SET_TOPIC("UTIL")
-int Util::read() { return (TOPIC()[0] == 'U' ? 1 : 0) - legacy::proj::other::one(); }
+int Util::read() { return (TOPIC()[0] == 'U' ? 1 : 0) - acme::proj::other::one(); }
 } } }
 int main() { return legacy::proj::rx::Util::read(); }
--- other.h
+++ other.h
@@ -1,4 +1,4 @@
 #pragma once
-namespace legacy { namespace proj { namespace other {
+namespace acme { namespace proj { namespace other {
 inline int one() { return 1; }
 } } }
"#;
/// The patch of `MAIN` without a `stay`, which is that of before.
const ALL_MOVES: &str = r#"--- m.cpp
+++ m.cpp
@@ -2,8 +2,8 @@
 #include "dep/topic.h"
 #include "util.h"
 #include "other.h"
-namespace legacy { namespace proj { namespace rx {
+namespace acme { namespace proj { namespace rx {
 SET_TOPIC("UTIL")
-int Util::read() { return (TOPIC()[0] == 'U' ? 1 : 0) - legacy::proj::other::one(); }
+int Util::read() { return (TOPIC()[0] == 'U' ? 1 : 0) - acme::proj::other::one(); }
 } } }
-int main() { return legacy::proj::rx::Util::read(); }
+int main() { return acme::proj::rx::Util::read(); }
--- other.h
+++ other.h
@@ -1,4 +1,4 @@
 #pragma once
-namespace legacy { namespace proj { namespace other {
+namespace acme { namespace proj { namespace other {
 inline int one() { return 1; }
 } } }
--- util.h
+++ util.h
@@ -1,4 +1,4 @@
 #pragma once
-namespace legacy { namespace proj { namespace rx {
+namespace acme { namespace proj { namespace rx {
 struct Util { static int read(); };
 } } }
"#;

struct Ran {
    root: case_scratch::Scratch,
    code: i32,
    said: String,
    summary: Value,
    patch: String,
}

/// Every program returns 0 from the sources, and from the image if one is published.
fn run(tag: &str, main: &str, files: &[(&str, &str)], policy: &str) -> Ran {
    let root = test_root(&format!("wp1123-{tag}"));
    let rounds = root.join("rounds");
    let options =
        ["--judged-control", "--outcome-digest", "only", "--rounds-dir", rounds.to_str().unwrap()];
    // The destination has declarations of its own.
    let main = format!("#include \"dep/there.h\"\n{main}");
    let there = "#pragma once\nnamespace acme { namespace proj { int there(); } }\n";
    let files = [&[("dep/there.h", there)], files].concat();
    let (code, said, summary) =
        run_to_end(&root, "1", &main, policy, &files, (&options, "c++23"), |_| {});
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    same_value("c++23", &root, &summary, 0);
    Ran { root, code, said, summary, patch }
}

/// The program, with `topic` as the header of the macro.
fn program(tag: &str, main: &str, topic: &str, policy: &str) -> Ran {
    let files = [("dep/topic.h", topic), ("util.h", UTIL), ("other.h", OTHER)];
    run(tag, main, &files, policy)
}

impl Ran {
    fn end(&self) -> (i32, &str) {
        (self.code, get_str(&self.summary, "stop_reason").unwrap())
    }

    /// Name and rule of every unit that stays.
    fn stayers(&self) -> Vec<(&str, &str)> {
        let census = get_field(&self.summary, "stayer_census").unwrap();
        let all = rows(census, "rows").iter();
        let mut all: Vec<_> =
            all.map(|row| (get_str(row, "name").unwrap(), get_str(row, "rule").unwrap())).collect();
        all.sort_unstable();
        all
    }

    /// Published, by the digest and at the first judgment. What stays.
    fn published(&self) -> Vec<(&str, &str)> {
        assert_eq!(self.end(), (0, "refusal_free"), "{}", self.said);
        self.stayers()
    }

    /// Nothing is published though every reader accepts the image. The one item is at the
    /// call and proposes `steps`.
    fn split(&self, place: (&str, u64, u64), staying: &str, kept: &str, steps: &[&str]) {
        assert_eq!((self.end(), &*self.patch), ((1, "conflicts"), ""), "{}", self.said);
        let list = json::parse(file(&self.root, "conflicts.json").as_bytes()).unwrap();
        let [item] = items(&list) else { panic!("{list:?}") };
        assert_eq!(what(item), ["spelling", "macro_locals_split", "gap", "refused"]);
        assert_eq!(at(item), place);
        let message = format!(
            "this call of a read-only macro writes {ENUM}, {SLOT} for this file alone. {staying} \
             names them and stays, and {kept} names them and is to move. One call is in one \
             namespace: with a `stay` of what is to move, all of it stays. A second call of the \
             macro in the part that moves is an edit by hand"
        );
        assert_eq!(get_str(item, "message"), Some(&*message));
        let lines: Vec<_> =
            rows(item, "resolutions").iter().map(|step| get_str(step, "line").unwrap()).collect();
        assert_eq!(lines, steps);
        let accepted = get_field(&list, "readers").and_then(|of| get_u64(of, "not_parsed"));
        assert_eq!(accepted, Some(0), "{list:?}");
    }
}

/// `main` with `peek` beside `Util::read`, and its value in that of the program.
fn with_peek(main: &str) -> String {
    let main = main.replace("int Util::read()", &format!("{PEEK}int Util::read()"));
    main.replace("rx::Util::read(); }", "rx::Util::read() + legacy::proj::rx::peek(); }")
}

/// The program. Before, the macro's declarations moved and its call in `Util::read` found
/// nothing (`sema_undeclared_var_use`), without a step.
#[test]
fn wp1123_what_the_macro_writes_stays_with_the_only_user() {
    let ran = program("stay", MAIN, TOPIC, STAY);
    assert_eq!(ran.published(), [(ENUM, LOCAL), (SLOT, LOCAL), HELD]);
    assert_eq!(ran.patch, OTHER_MOVES);
}

/// Without the `stay` nothing is different.
#[test]
fn wp1123_what_the_macro_writes_moves_with_users_that_move() {
    let ran = program("moves", MAIN, TOPIC, "");
    assert_eq!((ran.published(), &*ran.patch), (vec![], ALL_MOVES));
    let ran = program("both-move", &with_peek(MAIN), TOPIC, "");
    assert_eq!(ran.published(), []);
}

/// A `static` function, which has no unnamed namespace around it.
#[test]
fn wp1123_a_static_function_alone_stays_with_its_user() {
    let ran = program("static", MAIN, STATIC, STAY);
    assert_eq!(ran.published(), [HELD, ("legacy::proj::rx::topic_slot(int)", LOCAL)]);
    assert_eq!(ran.patch, OTHER_MOVES);
}

#[test]
fn wp1123_an_enumeration_with_a_name_stays_with_its_user() {
    let ran = program("named", MAIN, &TOPIC.replace("enum {", "enum Slot_ {"), STAY);
    let slot = ("legacy::proj::rx::(anonymous namespace)::Slot_", LOCAL);
    assert_eq!(ran.published(), [slot, (SLOT, LOCAL), HELD]);
    assert_eq!(ran.patch, OTHER_MOVES);
}

/// `peek` is to move and `Util` stays. The call is the only item, and with the step that
/// it proposes the run publishes.
#[test]
fn wp1123_users_on_both_sides_are_one_item_with_a_step() {
    let main = with_peek(MAIN);
    let ran = program("both", &main, TOPIC, STAY);
    let peek = ("legacy::proj::rx::peek()", KEPT);
    let step = "stay legacy::proj::rx::peek()";
    ran.split(("m.cpp", 6, 1), HELD.0, peek.0, &[step]);
    assert!(ran.stayers().contains(&peek), "{:?}", ran.stayers());

    let ran = program("both-declared", &main, TOPIC, &format!("{STAY}{step}\n"));
    let peek = (peek.0, HELD.1);
    assert_eq!(ran.published(), [(ENUM, LOCAL), (SLOT, LOCAL), HELD, peek]);
    assert!(ran.patch.contains("+namespace acme { namespace proj { namespace other {"));
}

/// `peek` has the name in the text of the source. No path to it is planned from there, so
/// an image in which `peek` moves does not parse either.
#[test]
fn wp1123_a_user_that_moves_and_has_the_name_in_owned_text_is_in_the_item_too() {
    let main = with_peek(MAIN).replace("{ return TOPIC()", "{ return topic_slot(0)");
    let ran = program("owned-text", &main, TOPIC, STAY);
    let peek = "legacy::proj::rx::peek()";
    ran.split(("m.cpp", 6, 1), HELD.0, peek, &[&format!("stay {peek}")]);
}

/// Where the user that stays has the name in the text of the source, an edit gives it the
/// path. So the declarations move with the other user, as before.
#[test]
fn wp1123_a_user_that_stays_and_can_have_the_path_holds_nothing() {
    let main = with_peek(MAIN).replace("(TOPIC()", "(topic_slot(0)");
    let ran = program("path", &main, TOPIC, STAY);
    assert_eq!(ran.published(), [HELD]);
    assert!(ran.patch.contains("(acme::proj::rx::topic_slot(0)[0] == 'U'"), "{}", ran.patch);
    assert!(ran.patch.contains("+namespace acme { namespace proj { namespace rx {"));
}

/// The same without another user. Every user stays, so the declarations do. Before, they
/// moved alone, and the patch closed and opened the namespace around `Util::read`.
#[test]
fn wp1123_the_only_user_keeps_the_declarations_though_it_can_have_the_path() {
    let main = MAIN.replace("(TOPIC()", "(topic_slot(0)");
    let ran = program("only", &main, TOPIC, STAY);
    assert_eq!(ran.published(), [(ENUM, LOCAL), (SLOT, LOCAL), HELD]);
    assert_eq!(ran.patch, OTHER_MOVES.replace("(TOPIC()", "(topic_slot(0)"));
}

/// The user is a template that nothing instantiates, and its call depends on a parameter.
/// What the lookup at its definition found is the only record of the use.
#[test]
fn wp1123_a_template_that_finds_a_declaration_at_its_definition_is_a_user() {
    let topic = TOPIC.replace("topic_slot(TOPIC_SLOT_)", "1\n#define TOPIC_AT(AT) topic_slot(AT)");
    let deep = "template <class T> int deep(T at) { return TOPIC_AT(at)[0]; }\nint Util::read()";
    let main = MAIN.replace("int Util::read()", deep).replace("(TOPIC()[0] == 'U' ? 1 : 0)", "1");
    let ran = program("template", &main, &topic, "stay legacy::proj::rx::deep\n");
    let held = ran.published();
    assert_eq!(held[..2], [(ENUM, LOCAL), (SLOT, LOCAL)], "{held:?}");
    assert!(held.len() == 3 && held[2].1 == HELD.1, "{held:?}");
}

/// The user stays by a rule: `lost` is a member without a definition, and it is called.
#[test]
fn wp1123_a_user_that_a_rule_holds_is_as_one_of_the_steps_file() {
    let util = UTIL.replace("read();", "read(); static int lost();");
    let call = "inline int dead() { return legacy::proj::rx::Util::lost(); }\n";
    let files = [("dep/topic.h", TOPIC), ("util.h", &*util), ("other.h", OTHER)];
    let held = (HELD.0, "S2:member");
    let ran = run("rule", &(MAIN.to_owned() + call), &files, "");
    assert_eq!(ran.published(), [(ENUM, LOCAL), (SLOT, LOCAL), held]);

    let main = with_peek(MAIN) + call;
    let ran = run("rule-both", &main, &files, "");
    ran.split(("m.cpp", 6, 1), held.0, "legacy::proj::rx::peek()", &[STAY_PEEK]);
    let ran = run("rule-declared", &main, &files, STAY_PEEK);
    let peek = ("legacy::proj::rx::peek()", HELD.1);
    assert_eq!(ran.published(), [(ENUM, LOCAL), (SLOT, LOCAL), held, peek]);
}

/// The call is in an owned header that two sources read, and each has its own copy of the
/// declarations. The header is one text, so there is one decision.
#[test]
fn wp1123_a_call_in_a_header_has_one_side_for_all_its_readers() {
    let call = "#pragma once
#include \"dep/topic.h\"
namespace legacy { namespace proj { namespace rx {
SET_TOPIC(\"UTIL\")
} } }
";
    let main = MAIN.replace("dep/topic.h", "call.h").replace("SET_TOPIC(\"UTIL\")\n", "");
    let second = format!(
        "#include \"call.h\"\nnamespace legacy {{ namespace proj {{ namespace rx {{\n{PEEK}}} }} }}\n"
    );
    let none = second.replace("TOPIC()[0] == 'U' ? 0 : 1", "0");
    let with = |second| {
        [
            ("dep/topic.h", TOPIC),
            ("util.h", UTIL),
            ("other.h", OTHER),
            ("call.h", call),
            ("b.cpp", second),
        ]
    };
    let ran = run("header", &main, &with(&second), STAY);
    ran.split(("call.h", 4, 1), HELD.0, "legacy::proj::rx::peek()", &[STAY_PEEK]);
    // The other source has no user.
    let ran = run("header-one", &main, &with(&none), STAY);
    assert_eq!(ran.published(), [(ENUM, LOCAL), (SLOT, LOCAL), HELD]);
    assert!(!ran.patch.contains("+++ call.h"), "{}", ran.patch);
}

/// The new namespace has a function of the same name and type that returns another string.
/// A `peek` that moves alone would find it and return 1.
#[test]
fn wp1123_a_function_of_the_new_namespace_takes_no_user() {
    let other = "namespace acme { namespace proj { namespace rx {
inline const char* topic_slot(int) { return \"X\"; }
} } }
";
    let topic = TOPIC.to_owned() + other;
    let main = with_peek(MAIN);
    for (tag, policy) in [("taken", STAY), ("taken-without", "")] {
        let ran = program(tag, &main, &topic, policy);
        assert_eq!((ran.end(), &*ran.patch), ((1, "conflicts"), ""), "{}", ran.said);
    }
    let ran = program("taken-declared", &main, &topic, &format!("{STAY}{STAY_PEEK}\n"));
    assert_eq!(ran.published().len(), 4, "{}", ran.patch);
}

/// Control: the macro is of an owned header, which is not what the rule speaks of.
#[test]
fn wp1123_the_macro_of_an_owned_header_is_as_before() {
    let main = MAIN.replace("dep/", "");
    let ran =
        run("owned", &main, &[("topic.h", TOPIC), ("util.h", UTIL), ("other.h", OTHER)], STAY);
    assert_eq!((ran.end(), &*ran.patch), ((1, "conflicts"), ""), "{}", ran.said);
    let list = json::parse(file(&ran.root, "conflicts.json").as_bytes()).unwrap();
    let [item] = items(&list) else { panic!("{list:?}") };
    assert_eq!(what(item)[..2], ["spelling", "sema_undeclared_var_use"]);
    assert_eq!(at(item), ("topic.h", 7, 28));
    let [step] = rows(item, "resolutions") else { panic!("{item:?}") };
    assert_eq!(get_str(step, "line"), Some(&*format!("stay {ENUM}")));
}
