//! WP-726 (`spec/migrate.md` §2.2, §9). One text of an opening, a directive or
//! a macro invocation, declares a class that stays and one that moves. No cut
//! parts them, and the refusal names only the classes of that text. If each of
//! them has another opening that is written, they alone stay first, and the
//! whole opening only if it is refused again.
//!
//! The programs return 3 if their sum has the value that `main` gives it, so
//! Clang and GCC check that value before each run and in what it publishes.
//! The tests named `limit_*` are STATED LIMITS and not wanted behaviour.
use super::refused_openings::{
    ALL, ASSUME, ENGINE, End, FN, Files, LADDERS, LISTED, MASK, STANDARDS, header, kept, run,
};
use super::wp820_holds::states;

const NAMED: &str = "a.h: Mask (stay_not_honoured, named)";
const WHOLE: &str = "a.h: Other (stay_not_honoured)";
const OTHER: &str = "class Other {\npublic:\n  int o = 1;\n};\n";
const REST: [&str; 3] = ["a.h", "c.h", "m.cpp"];
const NOTHING: End = ("refusal_free", &[]);

/// The main file: it includes `headers`, defines `parts`, and compares `sum`.
fn main_file(headers: &[&str], parts: &str, sum: &str, value: u8) -> (&'static str, String) {
    let includes =
        headers.iter().map(|h| format!("#include \"{h}\"\n")).collect::<Vec<_>>().concat();
    let main = format!("int main() {{ return ({sum}) == {value} ? 3 : 1; }}\n");
    ("m.cpp", format!("{includes}{parts}{main}"))
}

/// `a.h` declares `Fn` and `Mask` in `text`, defines both, and goes on with
/// `body`. `c.h` declares `Mask` and `Other` again. `sum` is added to the two
/// that `m.cpp` has.
fn shared(text: &str, body: &str, parts: &str, sum: &str, value: u8) -> Files {
    let mut files = header(&[text, FN, MASK, body].concat(), false);
    let declared = "#pragma once\nnamespace legacy {\nclass Mask;\nclass Other;
int size(const Mask &);\nint size(const Other &);\n}\n";
    files.push(("c.h", declared.into()));
    let parts = format!(
        "int legacy::size(const Mask &m) {{ return m.bits; }}
int legacy::size(const Other &m) {{ return m.o; }}\n{parts}"
    );
    let sum = format!("legacy::size(legacy::Mask()) + legacy::size(legacy::Other()){sum}");
    files.push(main_file(&["a.h", "c.h"], &parts, &sum, value));
    files
}

/// Only `Mask` stays, `rest` is published, and the ordinary mode ends with
/// `ordinary`.
fn named(tag: &str, files: &Files, extra: &[&str], rest: &[&str], ordinary: End) {
    kept(tag, files, extra, &[NAMED], rest, ordinary);
}

fn add(files: &mut Files, name: &'static str, body: &str) {
    files.push((name, format!("#pragma once\nnamespace legacy {{\n{body}}}\n")));
    let main = files.iter_mut().find(|f| f.0 == "m.cpp").unwrap();
    let last = "#include \"c.h\"\n";
    main.1 = main.1.replace(last, &format!("{last}#include \"{name}\"\n"));
}

/// Classes tied to `Mask`, which stay with it.
fn tied() -> String {
    let tied = |i| format!("class Tied{i} {{\n  friend class Mask;\npublic:\n  int t = 1;\n}};\n");
    (0..3).map(tied).collect::<Vec<_>>().concat()
}
const TIED: &str = " + legacy::Tied0().t + legacy::Tied1().t + legacy::Tied2().t";

/// `Other` moves out of an opening that keeps `Mask` for a macro invocation or
/// a directive. The rest of `list.def` is a hazard for a later cut if it has
/// an `#undef`, so that directive needs the placement assumptions.
#[test]
fn only_what_shares_a_text_with_a_stayer_stays() {
    named("shared-directive", &shared(LISTED, OTHER, "", "", 2), &[ASSUME], &REST, NOTHING);
    let both = "#define BOTH class Fn; class Mask;\nBOTH\n";
    let mut open = shared(LISTED, OTHER, "", "", 2);
    let list = open.iter_mut().find(|f| f.0 == "list.def").unwrap();
    list.1 = list.1.replace("#undef ITEM\n", "");
    let mut outside = open.clone();
    let define = "#define ITEM(C) class C;\n";
    outside[0].1 =
        outside[0].1.replace(define, "").replace("namespace", &format!("{define}namespace"));
    for (extra, with) in [(&[][..], ""), (&[ASSUME], "-assumed")] {
        let tag = |name: &str| format!("shared-{name}{with}");
        let invocation = shared(both, OTHER, "", "", 2);
        named(&tag("invocation"), &invocation, extra, &REST, NOTHING);
        named(&tag("open"), &open, extra, &REST, NOTHING);
        named(&tag("outside"), &outside, extra, &REST, NOTHING);
    }
}

/// What names `Other` or `Mask` elsewhere finds the same declarations: an
/// overload set in two files, a template and a macro of the dependency, and a
/// specialization of a template that stays.
#[test]
fn the_rest_of_a_shared_opening_keeps_its_meaning() {
    let put = [OTHER, "inline int mix(int) { return 1; }\n"].concat();
    let mut overloads = shared(LISTED, &put, "", " + legacy::mix(1) + legacy::mix(1L)", 5);
    add(&mut overloads, "b.h", "inline int mix(long) { return 2; }\n");
    named("overloads", &overloads, &[ASSUME], &ALL, ("refusal_free", &["a.h", "b.h", "m.cpp"]));
    let bits = OTHER.replace("int o = 1;", "int o = 1, bits = 1;");
    let sum = " + legacy::tell(legacy::Mask()) + legacy::tell(legacy::Other())";
    named("told", &shared(LISTED, &bits, "", sum, 4), &[ASSUME], &REST, NOTHING);
    let wrap = "namespace legacy {\nWRAP(Other, Ref)\n}\n";
    let wrapped = shared(LISTED, OTHER, wrap, " + (legacy::unwrap(nullptr) == nullptr)", 3);
    named("wrapped", &wrapped, &[ASSUME], &REST, NOTHING);
    let special = "template <> struct Info<Other> { static int id() { return 5; } };\n";
    let special = [OTHER, special].concat();
    let special = shared(LISTED, &special, "", " + legacy::Info<legacy::Other>::id()", 7);
    named("special", &special, &[ASSUME], &REST, NOTHING);
}

/// `put(int)` moves away from the `put(long)` of the dependency, which `call`
/// must not choose.
#[test]
fn an_overload_leaves_a_shared_opening_and_is_still_called() {
    let parts = "int legacy::put(int) { return 1; }\nint legacy::call() { return put(1); }\n";
    let body = [OTHER, "int put(int);\n"].concat();
    let mut files = shared(LISTED, &body, parts, " + legacy::call()", 3);
    let c = files.iter_mut().find(|f| f.0 == "c.h").unwrap();
    c.1.push_str("namespace legacy {\nint put(int);\nint call();\n}\n");
    named("put", &files, &[ASSUME], &REST, ("refusal_free", &REST));
}

/// `Mask` has another opening, so what is tied to it stays in either step. The
/// rest of the opening moves.
#[test]
fn what_is_tied_to_a_class_of_a_shared_text_stays_with_it() {
    let mut files = shared(LISTED, OTHER, "", TIED, 5);
    add(&mut files, "b.h", &tied());
    let stays = format!("{NAMED}, + Tied0, + Tied1, + Tied2");
    kept("held-tied", &files, &[ASSUME], &[&stays], &REST, NOTHING);
}

/// The engine rejected these two programs when the whole opening stayed:
/// `Base` moved without `Other`, whose member a macro defines with both names,
/// and `Der` moved without its base and without `Other`, which `of` names.
#[test]
fn the_engine_publishes_what_it_rejected_with_the_whole_opening_kept() {
    let derived = "class Base {\npublic:\n  int o = 1;\n};
class Other : public Base {\npublic:\n  Base *get();\n};\nGET(Other, Base)\n";
    let mut argument = shared(LISTED, derived, "", "", 2);
    let get =
        "#define GET(C, V) \\\n  inline V *C::get() { V *p = this; return p; }\nnamespace legacy";
    argument[0].1 = argument[0].1.replacen("namespace legacy", get, 1);
    named("two-scopes", &argument, &[ASSUME], &REST, NOTHING);
    let der = "class Der : public Mask {\npublic:\n  int d = 1;\n};
template <class T> int of(const T &) { return sizeof(T) == sizeof(Other); }\n";
    let sum = " + legacy::Der().d + legacy::Der().bits + of(legacy::Other())";
    let derived = shared(LISTED, &[OTHER, der].concat(), "", sum, 5);
    named("derived", &derived, &[ASSUME], &REST, ("refusal_free", &["a.h", "m.cpp"]));
}

/// The header `other`, which `a.h` precedes or not, declares `Two` and `Six`
/// beside `Fn` after a table, and `g.h` declares them again.
fn two_openings(text: &str, other: &'static str, a_first: bool) -> Files {
    let far = "int far(const legacy::Two &t) { return t.t; }
int far(const legacy::Six &t) { return t.s; }\n";
    let mut files = shared(text, OTHER, far, " + far(legacy::Two()) + far(legacy::Six())", 4);
    let a = if a_first { "#include \"a.h\"\n" } else { "" };
    let after_table = header(
        "class Fn;\nclass Two { public: int t = 1; };\nclass Six { public: int s = 1; };\n",
        true,
    );
    for (name, text) in after_table {
        match name {
            "a.h" => files.push((
                other,
                text.replace("#include \"kind.h\"", &format!("{a}#include \"kind.h\"")),
            )),
            _ => files.push((name, text)),
        }
    }
    files.push((
        "g.h",
        "#pragma once\nnamespace legacy {\nclass Two;\nclass Six;\n}
int far(const legacy::Two &);\nint far(const legacy::Six &);\n"
            .into(),
    ));
    let main = files.iter_mut().find(|f| f.0 == "m.cpp").unwrap();
    main.1 =
        main.1.replace("\"c.h\"\n", &format!("\"c.h\"\n#include \"{other}\"\n#include \"g.h\"\n"));
    files
}

/// Two openings of one plan are refused. Each has its own step: one keeps what
/// its refusal names, the other, which has no cut after its table, all its
/// movers. With the assumptions that one is cut. A plan reads its openings by
/// path, so the one that stays whole is read last and, as `0.h`, first.
#[test]
fn each_opening_of_a_plan_has_its_own_step() {
    let both = "#define BOTH class Fn; class Mask;\nBOTH\n";
    let cut = "stay_not_honoured:placement:conditional_arm_changes_scope";
    let one: End = ("refusal_free", &["kind.h"]);
    let late: End = ("refusal_free", &["b.h", "g.h", "kind.h", "m.cpp"]);
    let early: End = ("refusal_free", &["0.h", "g.h", "kind.h", "m.cpp"]);
    for (tag, a_first, rest) in [
        ("two-kinds", false, late),
        ("two-kinds-turned", true, late),
        ("two-kinds-whole-first", false, early),
    ] {
        let other = rest.1[0];
        let whole = format!("{other}: Six ({cut}), {other}: Two ({cut})");
        let mut steps = [NAMED, &whole];
        steps.sort_unstable();
        let changed = ["a.h", "c.h", "kind.h", "m.cpp"];
        kept(tag, &two_openings(both, other, a_first), &[], &[&steps.join(", ")], &changed, one);
        let mut all = ["a.h", other, "c.h", "g.h", "kind.h", "m.cpp"];
        all.sort_unstable();
        let assumed = two_openings(LISTED, other, a_first);
        named(&format!("{tag}-assumed"), &assumed, &[ASSUME], &all, rest);
    }
}

/// Neither `Mask` nor `Other` has a written opening in the first plan, since both
/// of their openings are refused. No class can stay for `a.h` then, and its first
/// step is still to come. With `First` kept the other opening is written, and now
/// that step keeps `Mask` alone. The order of the two files changes nothing.
#[test]
fn an_opening_takes_its_first_step_in_the_plan_that_can_use_it() {
    let both = "#define BOTH class Fn; class Mask;\nBOTH\n";
    let first = "#define ONE class Fn; class First;\nONE\nclass Mask;\nclass Other;
int size(const Mask &);\nint size(const Other &);\nint size(const First &);\n";
    let defined = "#pragma once\nnamespace legacy {\nclass First {\npublic:\n  int f = 1;\n};\n}\n";
    let sizes = "int legacy::size(const Mask &m) { return m.bits; }
int legacy::size(const Other &m) { return m.o; }
int legacy::size(const First &m) { return m.f; }\n";
    let sum = "legacy::size(legacy::Mask()) + legacy::size(legacy::Other()) + \
               legacy::size(legacy::First())";
    let classes = [both, FN, MASK, OTHER].concat();
    let end: End = ("refusal_free", &["a.h", "m.cpp", "p.h"]);
    for (tag, [a, p]) in [("late-step", ["a.h", "p.h"]), ("late-step-turned", ["p.h", "a.h"])] {
        let one = |name, body: &str| (name, header(body, false).remove(0).1);
        let files = vec![
            one(a, &classes),
            one(p, first),
            ("q.h", defined.into()),
            main_file(&[a, p, "q.h"], sizes, sum, 3),
        ];
        let steps = [(p, "First"), (a, "Mask")];
        let steps = steps.map(|(at, class)| format!("{at}: {class} (stay_not_honoured, named)"));
        let steps = steps.each_ref().map(String::as_str);
        kept(tag, &files, &[], &steps, end.1, end);
    }
}

/// `Low` stays with `Mask`, and shares a text with a class that moves. So the
/// opening is refused again, and now all of it stays. The third plan has
/// nothing more to keep and is judged, although its refusal names a part only.
#[test]
fn an_opening_that_is_refused_again_stays_whole() {
    let low = |friend: &str| {
        format!("class Low {{\n  friend class Mask;\n{friend}public:\n  int l = 1;\n}};\n")
    };
    let high = "class High {\npublic:\n  int h = 1;\n};\n";
    let with_high = |text: &str, body: &str| {
        let size = "int legacy::size(const High &m) { return m.h; }\n";
        let sum = " + legacy::Low().l + legacy::size(legacy::High())";
        let mut files = shared(text, body, size, sum, 4);
        let c = files.iter_mut().find(|f| f.0 == "c.h").unwrap();
        c.1.push_str("namespace legacy {\nclass High;\nint size(const High &);\n}\n");
        files
    };
    let first = format!("{NAMED}, + Low");
    let both = format!("a.h: High (stay_not_honoured), {WHOLE}");
    let lists = [LISTED, &LISTED.replace("list.def", "low.def")].concat();
    let mut again = shared(&lists, &[&low(""), OTHER].concat(), "", " + legacy::Low().l", 3);
    again.push(("low.def", "ITEM(Low)\nITEM(Other)\n#undef ITEM\n".into()));
    kept("again", &again, &[ASSUME], &[&first, WHOLE], &["c.h", "m.cpp"], NOTHING);
    let mut chain = with_high(&lists, &[&low(""), high, OTHER].concat());
    chain.push(("low.def", "ITEM(Low)\nITEM(High)\n#undef ITEM\n".into()));
    kept("again-named", &chain, &[ASSUME], &[&first, &both], &["c.h", "m.cpp"], NOTHING);
    // WP-820 §3: the plan of the first hold is replaced before a judgment.
    for standard in STANDARDS {
        let run = run("again-holds", &again, standard, &[ENGINE, &[ASSUME]].concat(), &[]);
        let want = [2, 3].map(|plan| (plan, vec![(3, "cleared")]));
        assert_eq!(states(run.keeping()), want, "{standard}");
    }
    for mode in [ENGINE, LADDERS] {
        let run = run("again-text", &again, STANDARDS[0], &[mode, &[ASSUME]].concat(), &[]);
        for step in ["named in the refusal", "the whole opening"] {
            let line = format!(": 1 mover(s) stay, stay_not_honoured ({step})\n");
            assert_eq!(run.keeping_said().matches(&line).count(), 1, "{}", run.keeping_said());
        }
    }
    // A class that only a friend line of `Low` names stays with `Low` (WP-740).
    // That refuses nothing, and the rest of the opening moves.
    let ghost = low("  friend class Ghost;\n");
    let first = format!("{NAMED}, + Ghost, + Low");
    let friend = shared(LISTED, &[&ghost, OTHER].concat(), "", " + legacy::Low().l", 3);
    kept("friend", &friend, &[ASSUME], &[&first], &REST, NOTHING);
    let more = with_high(LISTED, &[&ghost, OTHER, high].concat());
    kept("friend-more", &more, &[ASSUME], &[&first], &REST, NOTHING);
}

/// `a.h` is the only opening of `Mask`, so every use keeps its old name and it
/// needs no plan. `Other` has another.
fn named_without_another_opening(sum: &str, value: u8) -> Files {
    let mut files = header(&[LISTED, FN, MASK, OTHER].concat(), false);
    let c = "#pragma once\nnamespace legacy {\nclass Other;\nint size(const Other &);\n}\n";
    files.push(("c.h", c.into()));
    let size = "int legacy::size(const Other &m) { return m.o; }\n";
    let sum = format!("legacy::Mask().bits + legacy::size(legacy::Other()){sum}");
    files.push(main_file(&["a.h", "c.h"], size, &sum, value));
    files
}

/// Were `Mask` to stay first, the three classes tied to it would stay too. They
/// move as it is, so the whole opening stays at once: `Other` alone.
#[test]
fn a_named_class_with_no_other_opening_holds_back_nothing_tied_to_it() {
    let mut files = named_without_another_opening(TIED, 5);
    add(&mut files, "b.h", &tied());
    kept("named-tied", &files, &[ASSUME], &[WHOLE], &["b.h", "c.h", "m.cpp"], NOTHING);
}

/// Were `Mask` to stay first, `Ghosted` would stay with it. That would divide
/// the opening of `n.h`, where one text declares it with `Third` and `Fourth`,
/// and cost those two another plan. A class that only a friend line names would
/// stay with `Ghosted` and divide nothing (WP-740).
#[test]
fn a_named_class_with_no_other_opening_costs_no_other_file() {
    let sum =
        " + legacy::size(legacy::Third()) + legacy::size(legacy::Fourth()) + legacy::Ghosted().g";
    let mut files = named_without_another_opening(sum, 5);
    let sizes = "int size(const Third &);\nint size(const Fourth &);\n";
    add(&mut files, "k.h", &["class Third;\nclass Fourth;\n", sizes].concat());
    add(
        &mut files,
        "n.h",
        "class Ghosted {\n  friend class Mask;\n  friend class Ghost;\npublic:\n  int g = 1;\n};
class Third {\npublic:\n  int t = 1;\n};\nclass Fourth {\npublic:\n  int t = 1;\n};\n",
    );
    let main = files.iter_mut().find(|f| f.0 == "m.cpp").unwrap();
    let sizes = "int legacy::size(const Third &m) { return m.t; }
int legacy::size(const Fourth &m) { return m.t; }\n";
    main.1 = main.1.replace("int main", &format!("{sizes}int main"));
    let rest = ["c.h", "k.h", "m.cpp", "n.h"];
    let ordinary: End = ("refusal_free", &["k.h", "m.cpp", "n.h"]);
    kept("named-next", &files, &[ASSUME], &[WHOLE], &rest, ordinary);
    let n = files.iter_mut().find(|f| f.0 == "n.h").unwrap();
    n.1 = n.1.replace("  friend class Ghost;\n", "").replace(
        "namespace legacy {\n",
        "#define THREE class Ghosted; class Third; class Fourth;\nnamespace legacy {\nTHREE\n",
    );
    kept("named-next-text", &files, &[ASSUME], &[WHOLE], &rest, NOTHING);
}

/// STATED LIMIT. The directive also declares `Mask` and `Leaf`, whose only
/// opening is this one. `Far` has another, but the whole opening stays for it,
/// and with it all that the program could publish. Were `Mask` and `Leaf` to
/// stay first, `Far`, `use` and `Other` would move. The rule gives that up for
/// the two programs above.
#[test]
fn limit_named_classes_with_no_other_opening_keep_the_whole_opening() {
    let leaf = "class Leaf : public Mask {\npublic:\n  int l = 2;\n};\n";
    let body = ["class Far;\n", LISTED, FN, MASK, leaf, OTHER, "int use(const Far &);\n"].concat();
    let mut files = header(&body, false);
    let list = files.iter_mut().find(|f| f.0 == "list.def").unwrap();
    list.1 = list.1.replace("ITEM(Mask)\n", "ITEM(Mask)\nITEM(Leaf)\n");
    let far =
        "class Far {\npublic:\n  int f = 4;\n};\ninline int use(const Far &x) { return x.f; }\n";
    let far = format!("#pragma once\n#include \"a.h\"\nnamespace legacy {{\n{far}}}\n");
    files.push(("far.h", far));
    let sum = "legacy::Fn().n + legacy::Mask().bits + legacy::Leaf().l + legacy::Other().o
      + legacy::use(legacy::Far())";
    files.push(main_file(&["far.h"], "", sum, 10));
    let step = "a.h: Far (stay_not_honoured), a.h: use(const Far &) (stay_not_honoured)";
    let ordinary: End = ("refusal_free", &["a.h", "far.h", "m.cpp"]);
    kept("named-alone", &files, &[ASSUME], &[step], &[], ordinary);
}
