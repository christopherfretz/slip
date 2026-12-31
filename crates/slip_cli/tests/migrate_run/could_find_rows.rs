//! Rows that differ only in what the unresolved lookups of a template could
//! find, and the comparison of the compiled code that decides them (WP-875,
//! `spec/landed/migrate/WP-799.md` §1, §2 and §4, `spec/verify.md` §4 step 2r).

use std::collections::BTreeMap;

use slip_model::Shard;
use slip_model::differing::RowSites;
use slip_model::verdict::FindingKind;

#[path = "could_find_rows/assertion_pairs.rs"]
mod assertion_pairs;

use super::changed_callee::{FOUND, found_another};
use super::emitted_images::{Compiler, Ran, clang};
use super::equal_undecided::{Case, compilers, left_out, moved, value};
use super::wp463_ladders::rows;
use super::*;

const ENGINE: &str = "--judged-control";
const CLOSED: &str = "--closed-world";
const HOLD: &str = "--hold-unseen-rows";

/// A program: `w` is in `acme` before the owned header, `t` in it after that.
/// `own` is in `legacy`, and `main` is the text of `m.cpp`.
#[derive(Clone, Copy)]
struct Text {
    w: &'static str,
    t: &'static str,
    own: &'static str,
    main: &'static str,
    policy: &'static str,
}

const NO_TEXT: Text = Text { w: "", t: "", own: "", main: "", policy: "" };

impl Text {
    fn case(self, tag: &str, further: &[(&'static str, &str)]) -> Case {
        let Self { w, t, own, main, policy } = self;
        let w = format!("#pragma once\nnamespace acme {{\n{w}\n}}\n");
        let t = format!("#pragma once\n#include \"dep/w.h\"\nnamespace acme {{\n{t}\n}}\n");
        let own = format!("#pragma once\n#include \"dep/w.h\"\nnamespace legacy {{\n{own}\n}}\n");
        let main = format!("#include \"own.h\"\n#include \"dep/t.h\"\n{main}\n");
        let files = [("dep/w.h", &*w), ("dep/t.h", &*t), ("own.h", &*own), ("m.cpp", &*main)];
        Case::with_policy(tag, policy, &[&files, further].concat())
    }

    fn run(self, tag: &str, compiler: &Compiler, standard: &str, further: &[&str]) -> Ran {
        self.case(tag, &[]).run(compiler, standard, &[&[ENGINE, CLOSED], further].concat())
    }
}

/// The shard of the first judgment of the reader `file`.
pub(super) fn first_shard(ran: &Ran, file: &str) -> Shard {
    shard_of(ran, file, &rows(&ran.summary, "judge_passes")[0])
}

fn shard_of(ran: &Ran, file: &str, judgment: &Value) -> Shard {
    let plan = Digest::from_hex(get_str(&ran.summary, "plan").unwrap()).unwrap();
    let reader = get_str(unit(&ran.summary, file), "observer").unwrap();
    let store = Store::open(&ran.root.join("store"), Access::Shared).unwrap();
    let round = get_u64(judgment, "verify_round").unwrap();
    let reader = Digest::from_hex(reader).unwrap();
    let bytes = store.read_shard(&plan, Phase::Verify, round, &reader).unwrap().unwrap();
    Shard::from_bytes(&bytes).unwrap()
}

/// The counters `verify.relaxed.*` of the first judgment of the reader `file`,
/// without that prefix, and those of the walk with their whole name; and the
/// kinds and names of its findings.
pub(super) fn judged(ran: &Ran, file: &str) -> Judged {
    said(first_shard(ran, file))
}

/// [`judged`] of the last judgment, which is the one of the published image.
pub(super) fn last_judged(ran: &Ran, file: &str) -> Judged {
    said(shard_of(ran, file, rows(&ran.summary, "judge_passes").last().unwrap()))
}

type Judged = (BTreeMap<String, u64>, Vec<(FindingKind, String)>);

fn said(shard: Shard) -> Judged {
    let counters = shard.counters.iter().filter_map(|c| {
        let name = c.name.strip_prefix("verify.relaxed.");
        let name = name.or_else(|| c.name.starts_with("digest.relax.").then_some(&*c.name));
        name.map(|name| (name.to_owned(), c.value))
    });
    let findings = shard.verdict.map_or(Vec::new(), |v| v.findings);
    (counters.collect(), findings.into_iter().map(|f| (f.kind, f.name)).collect())
}

fn counter(ran: &Ran, name: &str) -> u64 {
    judged(ran, "/m.cpp").0.get(name).copied().unwrap_or(0)
}

/// Verify marks one `changed` row and does not accept it, the compiled code is
/// equal, and the image is published with the row in the report.
fn released(ran: &Ran, compiler: &Compiler, standard: &str, value: i32, class: &str) {
    moved(ran, compiler, standard, [value, value]);
    let (counters, findings) = judged(ran, "/m.cpp");
    assert_eq!(counters.get("sets_only"), Some(&1), "{}: {counters:?}", ran.at);
    assert!(matches!(&findings[..], [(FindingKind::Changed, _)]), "{}: {findings:?}", ran.at);
    // Both images say where the row happened.
    let placed = first_shard(ran, "/m.cpp").differing_rows.unwrap();
    let known = |s: &Option<RowSites>| s.as_ref().is_some_and(|s| !s.holders.is_empty());
    assert!(placed.iter().all(|r| known(&r.pre) && known(&r.post)), "{}: {placed:?}", ran.at);
    let [reader] = rows(&ran.summary, "emitted") else { panic!("{}: {}", ran.at, ran.said) };
    let undecided = get_field(reader, "undecided").unwrap();
    let [row] = rows(undecided, "differing") else { panic!("{}: {undecided:?}", ran.at) };
    let said = ["row", "class", "why"].map(|field| get_str(row, field).unwrap());
    assert_eq!(said, ["changed", class, "sets of unresolved lookups only"], "{}", ran.at);
    let all = get_field(&ran.summary, "released_by_code_comparison").unwrap();
    assert_eq!(get_u64(get_field(all, "rows").unwrap(), class), Some(1), "{}: {all:?}", ran.at);
}

/// Verify alone refuses the first image: no compiler is asked. Nothing moves,
/// and the program is as it was.
fn refused_by_verify(ran: &Ran, compiler: &Compiler, standard: &str, before: i32) {
    refused_for(ran, compiler, standard, before, UNEQUAL);
}

/// Unequal relaxed digests, in one row.
const UNEQUAL: (&str, u64) = ("refused.digest", 1);

/// The same, with the counter `verify.relaxed.*` that says why.
fn refused_for(
    ran: &Ran,
    compiler: &Compiler,
    standard: &str,
    before: i32,
    (why, times): (&str, u64),
) {
    assert_eq!(ran.patch, "", "{}", ran.at);
    let (counters, findings) = judged(ran, "/m.cpp");
    assert_eq!(counters.get("sets_only"), None, "{}: {counters:?}", ran.at);
    assert_eq!(counters.get(why), Some(&times), "{}: {counters:?}", ran.at);
    let changed = findings.iter().any(|(kind, _)| *kind == FindingKind::Changed);
    assert!(changed, "{}: {findings:?}", ran.at);
    // Asked, the reader would be listed in one of the two.
    for list in ["emitted", "unconfirmed"] {
        assert!(rows(&ran.summary, list).is_empty(), "{}: {}", ran.at, ran.said);
    }
    assert_eq!(value(compiler, standard, &ran.root.join("src"), "-O0"), before, "{}", ran.at);
}

const PUT: Text = Text {
    w: "struct OS { int n = 0; OS &operator<<(int v) { n += v; return *this; } };",
    t: "template <class S, class T> S &&put(S &&s, const T &v) { s << v; return static_cast<S &&>(s); }",
    own: "enum Kind { A };\nacme::OS &operator<<(acme::OS &, Kind);",
    main: "acme::OS &legacy::operator<<(acme::OS &o, legacy::Kind) { return o << 5; }
int use() { acme::OS o; acme::put(o, 1); return o.n; }
int main() { acme::OS o; o << legacy::A; return use() + o.n; }",
    policy: "",
};

/// The operator that moves in is one more function that the pattern could
/// find; the specialization selects the member as before. An implicit
/// instantiation has code where it is used, so its class is the one for which
/// no record says that this reader compiles it (`WP-799.md` §2); an explicit
/// one is compiled here.
#[test]
fn gained_operator_set_is_released_by_equal_code() {
    let explicit = "acme::OS &legacy::operator<<(acme::OS &o, legacy::Kind) { return o << 5; }
template acme::OS &acme::put<acme::OS &, int>(acme::OS &, const int &);
int main() { acme::OS o; o << legacy::A; acme::put(o, 1); return o.n; }";
    for compiler in compilers() {
        for (text, class) in
            [(PUT, "not_known_compiled"), (Text { main: explicit, ..PUT }, "compiled_here")]
        {
            let ran = text.run(&format!("gained-{class}"), &compiler, "c++17", &[]);
            released(&ran, &compiler, "c++17", 6, class);
            let stdout = fs::read_to_string(ran.root.join("stdout")).unwrap();
            assert!(stdout.contains(" 2 movers, 0 stayers,"), "{}: {stdout}", ran.at);
            let (counters, _) = judged(&ran, "/m.cpp");
            let counters: Vec<_> = counters.iter().map(|(name, n)| (&**name, *n)).collect();
            let want = [
                ("digest.relax.sites.sets", 1),
                ("found_differs", 0),
                ("gained", 1),
                ("refused", 1),
                ("sets_only", 1),
            ];
            assert_eq!(counters, want, "{}", ran.at);
        }
    }
}

/// The operator that moves in is the better match for the call that this
/// reader instantiates.
#[test]
fn gained_candidate_that_is_selected_refuses() {
    let _back_out = back_out::back_out();
    let text = Text {
        own: "enum Kind { A };\nacme::OS &operator<<(acme::OS &, long);",
        main: "acme::OS &legacy::operator<<(acme::OS &o, long) { return o << 5; }
int main() { acme::OS o; acme::put(o, 1L); return o.n + legacy::A; }",
        ..PUT
    };
    for compiler in compilers() {
        let ran = text.run("selected", &compiler, "c++17", &[]);
        refused_by_verify(&ran, &compiler, "c++17", 1);
    }
}

/// §4: no reader compiles the pattern. The row is released and listed; the
/// option holds it, and what moves with it.
#[test]
fn pattern_nobody_instantiates_is_listed() {
    let _back_out = back_out::back_out();
    let main = "acme::OS &legacy::operator<<(acme::OS &o, legacy::Kind) { return o << 5; }
int main() { acme::OS o; o << legacy::A; return o.n; }";
    let text = Text { main, ..PUT };
    for compiler in compilers() {
        let ran = text.run("nobody", &compiler, "c++17", &[]);
        released(&ran, &compiler, "c++17", 5, "compiled_by_no_reader");
        let stdout = fs::read_to_string(ran.root.join("stdout")).unwrap();
        let listed = "released, compiled_by_no_reader: ";
        let line = stdout.lines().find_map(|line| line.strip_prefix(listed)).unwrap();
        assert!(line.contains("/dep/t.h:4: changed `template <class, class>"), "{line}");

        let held = text.run("nobody-held", &compiler, "c++17", &[HOLD]);
        left_out(&held, "--hold-unseen-rows: 1 row(s) that differ are not wholly in code");
        assert_eq!(counter(&held, "sets_only"), 1, "{}", held.at);
    }
}

/// `w` has the functions that a pattern finds, and what moves in is not chosen
/// by a call with an `OS`.
const NOT_CHOSEN: Text = Text {
    w: "struct OS { };\nchar emit(OS, long);",
    own: "struct K { };\nchar emit(K, int);",
    ..NO_TEXT
};

/// The same, but what moves in is the better match for `emit(OS(), 0)`, and
/// has another type.
const CHOSEN: Text = Text { own: "struct K { };\nint emit(acme::OS, int);", ..NOT_CHOSEN };

/// The text of `m.cpp` for a set that gains [`NOT_CHOSEN`]'s function.
macro_rules! with_emit {
    ($rest:literal) => {
        concat!("char legacy::emit(legacy::K, int) { return 1; }\n", $rest)
    };
}

/// A set in a signature is a site like one in a body: the rule asks for
/// equal selections, not for a place in the declaration.
#[test]
fn set_in_a_signature_is_released_by_equal_code() {
    let calls = with_emit!("int main() { return acme::show(acme::OS()); }");
    let texts = [
        (
            "result",
            "template <class T> auto show(const T &v) -> decltype(emit(v, 0)) { return 7; }",
        ),
        (
            "parameter",
            "template <class T> int show(const T &v, decltype(emit(T(), 0)) * = nullptr) { return 7; }",
        ),
    ];
    for compiler in compilers() {
        for (tag, t) in texts {
            let text = Text { t, main: calls, ..NOT_CHOSEN };
            let ran = text.run(&format!("signature-{tag}"), &compiler, "c++17", &[]);
            released(&ran, &compiler, "c++17", 7, "not_known_compiled");
        }
    }
}

/// `show` with a second overload for a failed substitution.
const SHOW: &str =
    "template <class T> auto show(const T &v, int) -> decltype(emit(v, 0), 1) { return 3; }
template <class T> int show(const T &v, long) { return 4; }";

/// The function that moves in is selected in the signature: the type of the
/// result changes, a substitution that failed succeeds, a deduction guide
/// gives another class.
#[test]
fn candidate_selected_in_a_signature_refuses() {
    let _back_out = back_out::back_out();
    let result = "template <class T> auto show(const T &v) -> decltype(emit(v, 0)) { return 7; }";
    let guide = "template <class T> struct G { T t; template <class U> G(U) : t() {} };
template <class T> G(T t) -> G<decltype(emit(t, 0))>;";
    let size = "int main() { return sizeof(acme::show(acme::OS())); }";
    let fails = Text { w: "struct OS { };\nvoid emit();", ..CHOSEN };
    let texts = [
        ("result", Text { t: result, main: size, ..CHOSEN }, 1),
        (
            "starts",
            Text { t: SHOW, main: "int main() { return show(acme::OS(), 0); }", ..fails },
            4,
        ),
        (
            "guide",
            Text { t: guide, main: "int main() { return sizeof(acme::G{acme::OS()}); }", ..CHOSEN },
            1,
        ),
    ];
    let compiler = clang();
    for (tag, text, before) in texts {
        let ran = text.run(&format!("signature-{tag}"), &compiler, "c++17", &[]);
        refused_by_verify(&ran, &compiler, "c++17", before);
    }
}

/// The function that moves away was selected in the signature of a template
/// that stays. The substitution fails after the move, and another overload is
/// called.
#[test]
fn substitution_that_starts_to_fail_refuses() {
    let _back_out = back_out::back_out();
    let own = "struct Pin { };\nint emit(Pin, int);
template <class T> auto show(const T &v, int) -> decltype(emit(v, 0), 1) { return 3; }
template <class T> int show(const T &v, long) { return 4; }";
    let main = "int legacy::emit(legacy::Pin, int) { return 1; }
int main() { return legacy::show(legacy::Pin(), 0); }";
    let policy = "stay legacy::Pin\nstay legacy::show\n";
    let text = Text { own, main, policy, ..NO_TEXT };
    let compiler = clang();
    let ran = text.run("fails", &compiler, "c++17", &[]);
    refused_by_verify(&ran, &compiler, "c++17", 3);
}

const BUILDER: Text = Text {
    own: "struct Null { };
struct Sink { int n = 0; Sink &operator<<(int v) { n += v; return *this; } };
Sink &operator<<(Sink &, Null);
struct Builder {
  Sink *s;
  Sink &sink() const { return *s; }
  template <class T> const Builder &operator<<(const T &v) const { sink() << v; return *this; }
};",
    main: "legacy::Sink &legacy::operator<<(legacy::Sink &o, legacy::Null) { return o << 5; }
int main() { legacy::Sink s; legacy::Builder b{&s}; b << 1; return s.n; }",
    policy: "stay legacy::Builder\nstay legacy::Sink\n",
    ..NO_TEXT
};

/// The template stays, and an operator that it could find moves away.
#[test]
fn lost_candidate_on_an_owned_stayer_is_released() {
    for compiler in compilers() {
        let ran = BUILDER.run("lost", &compiler, "c++17", &[]);
        released(&ran, &compiler, "c++17", 1, "not_known_compiled");
        assert_eq!((counter(&ran, "lost"), counter(&ran, "gained")), (1, 0), "{}", ran.at);
    }
}

/// The operator that moves away is the one that this reader selected. `Sink`
/// stays, so its namespace does not lead to the operator any more.
#[test]
fn lost_candidate_that_was_selected_refuses() {
    let _back_out = back_out::back_out();
    let text = Text {
        own: "struct Sink { int n = 0; Sink &operator<<(int v) { n += v; return *this; } };
Sink &operator<<(Sink &, long);
struct Builder {
  Sink *s;
  Sink &sink() const { return *s; }
  template <class T> const Builder &operator<<(const T &v) const { sink() << v; return *this; }
};",
        main: "legacy::Sink &legacy::operator<<(legacy::Sink &o, long) { return o << 5; }
int main() { legacy::Sink s; legacy::Builder b{&s}; b << 1L; return s.n; }",
        ..BUILDER
    };
    for compiler in compilers() {
        let ran = text.run("lost-selected", &compiler, "c++17", &[]);
        refused_by_verify(&ran, &compiler, "c++17", 5);
    }
}

/// The rule names no kind of declaration: a member of a class template.
#[test]
fn member_of_a_class_template_is_released() {
    let text = Text {
        t: "template <class P> struct Pair { P v; bool operator==(const Pair &r) const { return v == r.v; } };",
        own: "struct K { int k; };\nbool operator==(K, K);",
        main: "bool legacy::operator==(K a, K b) { return a.k == b.k; }
int main() { acme::Pair<int> a{1}, b{1}; return (a == b) + 2 * (legacy::K{1} == legacy::K{1}); }",
        ..NO_TEXT
    };
    for compiler in compilers() {
        let ran = text.run("member", &compiler, "c++17", &[]);
        released(&ran, &compiler, "c++17", 3, "not_known_compiled");
    }
}

/// The operands of `==` are a dependent call and a literal. The row is the set
/// of the operator, one site, and not the literal.
#[test]
fn operator_set_after_a_literal_operand() {
    let text = Text {
        t: "inline int cmp(const char *a, const char *b, unsigned long n) {
  int r = 0;
  for (unsigned long i = 0; i < n; ++i) r |= a[i] ^ b[i];
  return r;
}
struct Tok {
  const char *name() const { return \"ab\"; }
  template <unsigned long N> bool is(const char (&s)[N]) const { return cmp(name(), s, N - 1) == 0; }
};",
        own: "struct K { int k; };\nbool operator==(K, int);",
        main: "bool legacy::operator==(K a, int b) { return a.k == b; }
int main() { return acme::Tok().is(\"ab\") + 2 * (legacy::K{1} == 1); }",
        ..NO_TEXT
    };
    for compiler in compilers() {
        let ran = text.run("literal", &compiler, "c++17", &[]);
        released(&ran, &compiler, "c++17", 3, "not_known_compiled");
        assert_eq!(counter(&ran, "gained"), 1, "{}", ran.at);
    }
}

const EMPTY: Text = Text {
    own: "struct Pin { };\nint opt(Pin, int);
template <class T> int f(T t) { return opt(t, 1); }",
    main: "int legacy::opt(legacy::Pin, int) { return 6; }
int main() { return legacy::f(legacy::Pin()); }",
    policy: "stay legacy::Pin\nstay legacy::f\n",
    ..NO_TEXT
};

/// The one function that the pattern found moves away. The reader that
/// instantiates it does not parse, and the image falls with it, although the
/// row of the other reader is marked and its code is equal. Without such a reader the image is right
/// and the row is listed.
#[test]
fn set_becomes_empty() {
    let _back_out = back_out::back_out();
    let other = "#include \"own.h\"\nint other() { return legacy::opt(legacy::Pin(), 1); }\n";
    let named = "int legacy::opt(legacy::Pin, int) { return 6; }
int main() { return legacy::opt(legacy::Pin(), 1); }";
    for compiler in compilers() {
        let case = EMPTY.case("empty", &[("b.cpp", other)]);
        let ran = case.run(&compiler, "c++17", &[ENGINE, CLOSED]);
        assert_eq!(ran.patch, "", "{}", ran.at);
        assert_eq!(judged(&ran, "/b.cpp").0.get("sets_only"), Some(&1), "{}", ran.at);
        let stdout = fs::read_to_string(ran.root.join("stdout")).unwrap();
        let why = "first rejected {}/src/m.cpp: diagnostic: use of undeclared identifier 'opt'";
        let why = why.replace("{}", ran.root.to_str().unwrap());
        assert!(stdout.contains(&why), "{}: {stdout}", ran.at);
        assert_eq!(value(&compiler, "c++17", &ran.root.join("src"), "-O0"), 6, "{}", ran.at);

        let ran = Text { main: named, ..EMPTY }.run("empty-named", &compiler, "c++17", &[]);
        released(&ran, &compiler, "c++17", 6, "compiled_by_no_reader");
        assert_eq!(counter(&ran, "lost"), 1, "{}", ran.at);
    }
}

/// A set in a part of a declaration that is no body, of an `emit` that a call
/// with an `OS` and `0` selects.
struct Part {
    tag: &'static str,
    standard: &'static str,
    t: &'static str,
    main: &'static str,
    /// What the program returns.
    value: i32,
    /// The class of the row while the selection is the same, or why its place
    /// is not known.
    row: Result<&'static str, &'static str>,
}

const PARTS: [Part; 17] = [
    Part {
        tag: "enable-if",
        standard: "c++17",
        t: "template <bool, class T> struct on { };
template <class T> struct on<true, T> { using type = T; };
template <class T> typename on<sizeof(emit(T(), 0)) == 1, int>::type f(T, int) { return 3; }
template <class T> int f(T, long) { return 4; }",
        main: with_emit!("int main() { return acme::f(acme::OS(), 0); }"),
        value: 3,
        row: Ok("not_known_compiled"),
    },
    Part {
        tag: "noexcept",
        standard: "c++17",
        t: "template <class T> int f(T) noexcept(sizeof(emit(T(), 0)) == 1) { return 3; }",
        main: with_emit!(
            "int main() { return noexcept(acme::f(acme::OS())) + acme::f(acme::OS()); }"
        ),
        value: 4,
        row: Ok("not_known_compiled"),
    },
    Part {
        tag: "template-argument",
        standard: "c++17",
        t: "template <class T, int N = sizeof(emit(T(), 0))> int f(T) { return N; }",
        main: with_emit!("int main() { return acme::f(acme::OS()); }"),
        value: 1,
        row: Ok("not_known_compiled"),
    },
    Part {
        tag: "requires",
        standard: "gnu++20",
        t: "template <class T> requires (sizeof(emit(T(), 0)) == 1) int f(T) { return 3; }
template <class T> int f(T) { return 4; }",
        main: with_emit!("int main() { return acme::f(acme::OS()); }"),
        value: 3,
        row: Ok("not_known_compiled"),
    },
    Part {
        tag: "trailing-requires",
        standard: "gnu++20",
        t: "template <class T> int f(T) requires (sizeof(emit(T(), 0)) == 1) { return 3; }
template <class T> int f(T) { return 4; }",
        main: with_emit!("int main() { return acme::f(acme::OS()); }"),
        value: 3,
        row: Ok("not_known_compiled"),
    },
    // Named in an unevaluated operand only: there is no code of `show`.
    Part {
        tag: "only-named",
        standard: "c++17",
        t: "template <class T> auto show(const T &v) -> decltype(emit(v, 0)) { return 7; }",
        main: with_emit!("int main() { return sizeof(acme::show(acme::OS())); }"),
        value: 1,
        row: Ok("not_known_compiled"),
    },
    // The body is instantiated for the type of the result, and not compiled.
    Part {
        tag: "only-named-body",
        standard: "c++17",
        t: "template <class T> auto show(const T &v) { return emit(v, 0); }",
        main: with_emit!("int main() { return sizeof(acme::show(acme::OS())); }"),
        value: 1,
        row: Ok("compiled_by_no_reader"),
    },
    Part {
        tag: "only-constant",
        standard: "c++17",
        t: "template <class T> constexpr int f(T t) { return sizeof(emit(t, 0)); }",
        main: with_emit!("int main() { char a[acme::f(acme::OS())]; return sizeof a; }"),
        value: 1,
        row: Ok("not_known_compiled"),
    },
    Part {
        tag: "lambda",
        standard: "c++17",
        t: "template <class T> int f(T t) { return [&] { return sizeof(emit(t, 0)); }(); }",
        main: with_emit!("int main() { return acme::f(acme::OS()); }"),
        value: 1,
        row: Ok("not_known_compiled"),
    },
    Part {
        tag: "array-bound",
        standard: "c++17",
        t: "template <class T> struct A { char a[sizeof(emit(T(), 0))]; };",
        main: with_emit!("int main() { return sizeof(acme::A<acme::OS>); }"),
        value: 1,
        row: Ok("site_is_a_class"),
    },
    Part {
        tag: "guide",
        standard: "c++17",
        t: "template <class T> struct G { T t; template <class U> G(U) : t() {} };
template <class T> G(T t) -> G<decltype(emit(t, 0))>;",
        main: with_emit!("int main() { return sizeof(acme::G{acme::OS()}); }"),
        value: 1,
        row: Ok("not_known_compiled"),
    },
    Part {
        tag: "default-argument",
        standard: "c++17",
        t: "template <class T> int f(T, int n = sizeof(emit(T(), 0))) { return n; }",
        main: with_emit!("int main() { return acme::f(acme::OS()); }"),
        value: 1,
        row: Ok("not_known_compiled"),
    },
    Part {
        tag: "member-initializer",
        standard: "c++17",
        t: "template <class T> struct C { T t{}; int m = sizeof(emit(t, 0)); };",
        main: with_emit!("int main() { return acme::C<acme::OS>().m; }"),
        value: 1,
        row: Err("place/namespace"),
    },
    Part {
        tag: "variable-template",
        standard: "c++17",
        t: "template <class T> int v = sizeof(emit(T(), 0));",
        main: with_emit!("int main() { return acme::v<acme::OS>; }"),
        value: 1,
        row: Err("place/variable"),
    },
    Part {
        tag: "alias-template",
        standard: "c++17",
        t: "template <class T> using R = decltype(emit(T(), 0));",
        main: with_emit!("int main() { return sizeof(acme::R<acme::OS>); }"),
        value: 1,
        row: Err("place/namespace"),
    },
    Part {
        tag: "explicit",
        standard: "gnu++20",
        t: "template <class T> struct A { explicit(sizeof(emit(T(), 0)) == 4) A(int) {} };
int take(A<OS>);\nchar take(...);",
        main: with_emit!("int main() { return sizeof(acme::take(1)); }"),
        value: 4,
        row: Ok("site_is_a_class"),
    },
    Part {
        tag: "concept",
        standard: "gnu++20",
        t: "template <class T> concept can = sizeof(emit(T(), 0)) == 1;",
        main: with_emit!("int main() { return acme::can<acme::OS> ? 3 : 4; }"),
        value: 3,
        row: Err("place/namespace"),
    },
];

/// More places of the same selection, for the wrong programs only: a name, the
/// header and `main`, at C++17, and the counter that says why verify refuses. The
/// set in a generic lambda is no site, so no unit is relaxed. Each program returns 1.
const OTHER_PARTS: [(&str, &str, &str, (&str, u64)); 10] = [
    (
        "body",
        "template <class T> int f(T t) { return sizeof(emit(t, 0)); }",
        with_emit!("int main() { return acme::f(acme::OS()); }"),
        UNEQUAL,
    ),
    (
        "generic-lambda",
        "inline int f() { return [](auto t) { return sizeof(emit(t, 0)); }(OS()); }",
        with_emit!("int main() { return acme::f(); }"),
        ("digest.relax.sites.not_admitted", 1),
    ),
    (
        "enumerator",
        "template <class T> int f(T t) { enum { N = sizeof(emit(t, 0)) }; return N; }",
        with_emit!("int main() { return acme::f(acme::OS()); }"),
        UNEQUAL,
    ),
    (
        "member-enumerator",
        "template <class T> struct A { enum { N = sizeof(emit(T(), 0)) }; };",
        with_emit!("int main() { return acme::A<acme::OS>::N; }"),
        UNEQUAL,
    ),
    (
        "static-member",
        "template <class T> struct A { static const int n = sizeof(emit(T(), 0)); };",
        with_emit!("int main() { return acme::A<acme::OS>::n; }"),
        UNEQUAL,
    ),
    (
        "constructor-initializer",
        "template <class T> struct A { int n; A(T t) : n(sizeof(emit(t, 0))) {} };",
        with_emit!("int main() { return acme::A<acme::OS>(acme::OS()).n; }"),
        UNEQUAL,
    ),
    (
        "friend",
        "template <class T> struct A { friend int f(A) { return sizeof(emit(T(), 0)); } };",
        with_emit!("int main() { return f(acme::A<acme::OS>()); }"),
        UNEQUAL,
    ),
    (
        "member-template",
        "struct A { template <class T> int f(T t) { return sizeof(emit(t, 0)); } };",
        with_emit!("int main() { return acme::A().f(acme::OS()); }"),
        UNEQUAL,
    ),
    (
        "if-constexpr",
        "template <class T> int f(T t) {
  if constexpr (sizeof(emit(t, 0)) == 1) return 1; else return 4;
}",
        with_emit!("int main() { return acme::f(acme::OS()); }"),
        UNEQUAL,
    ),
    (
        "local-class",
        "template <class T> int f(T) {
  struct L { int g() { return sizeof(emit(T(), 0)); } };
  return L().g();
}",
        with_emit!("int main() { return acme::f(acme::OS()); }"),
        UNEQUAL,
    ),
];

/// Wrong programs: each part of a declaration in which a selection could have
/// no record. The function that moves in is selected in it, the value of the
/// program would change, and verify refuses by the selection.
#[test]
fn selection_outside_a_body_refuses() {
    let _back_out = back_out::back_out();
    let compiler = clang();
    let parts = PARTS.map(|p| (p.tag, p.standard, p.t, p.main, p.value, UNEQUAL));
    let others = OTHER_PARTS.map(|(tag, t, main, why)| (tag, "c++17", t, main, 1, why));
    for (tag, standard, t, main, value, why) in parts.into_iter().chain(others) {
        let main = main.strip_prefix(with_emit!("")).unwrap();
        let text = Text { t, main, ..CHOSEN };
        let ran = text.run(&format!("part-{tag}"), &compiler, standard, &[]);
        refused_for(&ran, &compiler, standard, value, why);
    }
}

/// The row is released in the class that `row` says, or held for the reason why
/// its place is not known.
fn released_or_held(
    ran: &Ran,
    compiler: &Compiler,
    standard: &str,
    value: i32,
    row: Result<&str, &str>,
) {
    match row {
        Ok(class) => released(ran, compiler, standard, value, class),
        Err(why) => {
            left_out(ran, "1 row(s) that differ have no known place: ");
            left_out(ran, why);
            assert_eq!(counter(ran, "sets_only"), 1, "{}", ran.at);
        }
    }
}

/// The same parts with a function that is not selected: verify never accepts
/// the row. It is released on equal code, or held where its place is not known.
#[test]
fn set_outside_a_body_is_released_or_held() {
    let _back_out = back_out::back_out();
    let compiler = clang();
    for Part { tag, standard, t, main, value, row } in PARTS {
        let text = Text { t, main, ..NOT_CHOSEN };
        let ran = text.run(&format!("part-same-{tag}"), &compiler, standard, &[]);
        released_or_held(&ran, &compiler, standard, value, row);
    }
}

/// The match of the partial specialization fails for `OS`, and succeeds when
/// `emit` has moved in: `P<OS>` is then another class. The row of the partial
/// specialization is marked, for a match records no selection.
const MATCH: Text = Text {
    w: "struct OS { };\nvoid emit();",
    t: "template <class T, class = void> struct P { static constexpr int v() { return 3; } };
template <class T> struct P<T, decltype(void(emit(T(), 0)))> { static constexpr int v() { return 4; } };",
    ..CHOSEN
};
/// The same, with the value in a static data member.
const MATCH_DATA: Text = Text {
    t: "template <class T, class = void> struct P { static constexpr int v = 3; };
template <class T> struct P<T, decltype(void(emit(T(), 0)))> { static constexpr int v = 4; };",
    ..MATCH
};
/// The reverse: the call is ambiguous when `emit` has moved in.
const MATCH_FAILS: Text = Text {
    w: "struct OS { };\nchar emit(OS, long);",
    own: "struct K { };\nint emit(acme::OS, char);",
    ..MATCH
};
/// The reverse by a function that moves away from a template that stays.
const MATCH_LOST: Text = Text {
    own: "struct Pin { };
int emit(Pin, int);
template <class T, class = void> struct P { static constexpr int v() { return 3; } };
template <class T> struct P<T, decltype(void(emit(T(), 0)))> { static constexpr int v() { return 4; } };",
    policy: "stay legacy::Pin\nstay legacy::P\n",
    ..NO_TEXT
};

/// The text of `m.cpp` for [`MATCH`]: `emit` and what follows it.
macro_rules! with_match {
    ($rest:literal) => {
        concat!("int legacy::emit(acme::OS, int) { return 1; }\n", $rest)
    };
}
macro_rules! with_match_fails {
    ($rest:literal) => {
        concat!("int legacy::emit(acme::OS, char) { return 1; }\n", $rest)
    };
}
macro_rules! with_match_lost {
    ($rest:literal) => {
        concat!("int legacy::emit(legacy::Pin, int) { return 1; }\n", $rest)
    };
}

/// Another specialization is used after the move: in the function itself, in a
/// constant, and in a branch that the optimizer takes. The code differs, and so do
/// the records of the match and of the class (WP-908).
#[test]
fn wp908_another_match_in_compiled_code_is_refused() {
    // How an assembler writes the four bytes: on x86-64, and on AArch64.
    const WORDS: [&str; 2] = ["`.long 3` became `.long 4`", "`.word 3` became `.word 4`"];
    const WORD: &str = WORDS[cfg!(target_arch = "aarch64") as usize];
    let _back_out = back_out::back_out();
    let programs = [
        ("used", MATCH, with_match!("int main() { return acme::P<acme::OS>::v(); }"), "3 became 4"),
        (
            "data",
            MATCH_DATA,
            with_match!("int main() { return acme::P<acme::OS>::v; }"),
            "3 became 4",
        ),
        (
            "size",
            Text {
                t: "template <class T, class = void> struct P { char c[3]; };
template <class T> struct P<T, decltype(void(emit(T(), 0)))> { char c[4]; };",
                ..MATCH
            },
            with_match!("int a = sizeof(acme::P<acme::OS>);\nint main() { return a; }"),
            WORD,
        ),
        (
            "fails",
            MATCH_FAILS,
            with_match_fails!("int main() { return acme::P<acme::OS>::v(); }"),
            "4 became 3",
        ),
        (
            "lost",
            MATCH_LOST,
            with_match_lost!("int main() { return legacy::P<legacy::Pin>::v(); }"),
            "4 became 3",
        ),
    ];
    for compiler in compilers() {
        for (tag, text, main, why) in programs {
            let ran = Text { main, ..text }.run(&format!("match-{tag}"), &compiler, "c++17", &[]);
            assert_eq!(counter(&ran, "sets_only"), 1, "{}", ran.at);
            left_out(&ran, "the compiler emits something else: ");
            found_another(&ran, "/m.cpp", why);
            let before = if why.contains("4 became 3") { 4 } else { 3 };
            let src = ran.root.join("src");
            assert_eq!(value(&compiler, "c++17", &src, "-O0"), before, "{}", ran.at);
        }
        let main = with_match!("int main() { return acme::P<acme::OS>::v() == 3 ? 1 : 2; }");
        let case = Text { main, ..MATCH }.case("match-branch", &[]);
        let (code, _, ran) =
            case.run_beside(&compiler, "c++17", &[ENGINE, CLOSED], "\"-O2\",\"-c\"", &[]);
        assert_eq!(code, 0, "{}", ran.at);
        assert_eq!(counter(&ran, "sets_only"), 1, "{}", ran.at);
        found_another(&ran, "/m.cpp", "the operand 1 became 2");
        assert_eq!(value(&compiler, "c++17", &ran.root.join("src"), "-O2"), 1, "{}", ran.at);
    }
}

/// Where no command compiles the use, no code differs. The records of the match
/// and of the class do, so equal code does not accept the reader (WP-908). With a
/// static data member the place is not known either.
#[test]
fn wp908_another_match_in_code_that_is_not_compiled_is_refused() {
    let _back_out = back_out::back_out();
    let programs = [
        (
            "gained",
            MATCH,
            with_match!(
                "inline int never() { return acme::P<acme::OS>::v(); }\nint main() { return 3; }"
            ),
        ),
        (
            "fails",
            MATCH_FAILS,
            with_match_fails!(
                "inline int never() { return acme::P<acme::OS>::v(); }\nint main() { return 3; }"
            ),
        ),
        (
            "lost",
            MATCH_LOST,
            with_match_lost!(
                "inline int never() { return legacy::P<legacy::Pin>::v(); }\nint main() { return 3; }"
            ),
        ),
    ];
    for compiler in compilers() {
        for (tag, text, main) in programs {
            let text = Text { main, ..text };
            let ran = text.run(&format!("unused-{tag}"), &compiler, "c++17", &[]);
            assert_eq!(counter(&ran, "sets_only"), 1, "{}", ran.at);
            found_another(&ran, "/m.cpp", FOUND);
        }
        let main = with_match!(
            "inline int never() { return acme::P<acme::OS>::v; }\nint main() { return 3; }"
        );
        let ran = Text { main, ..MATCH_DATA }.run("unused-data", &compiler, "c++17", &[]);
        found_another(&ran, "/m.cpp", "3 row(s) that differ have no known place: ");
    }
}

/// The text of `m.cpp` for [`STARTS`]: the operator, and a use that nothing calls.
macro_rules! with_rem {
    ($use:literal) => {
        concat!(
            "int legacy::operator%(acme::OS, int) { return 1; }\ninline int never() { return acme::",
            $use,
            "; }\nint main() { return 3; }"
        )
    };
}

/// Lookups of `t % 1` outside of the head of a partial specialization: a name,
/// the header and `main`, at C++20.
const STARTS: [(&str, &str, &str); 14] = [
    (
        "requires",
        "template <class T> requires requires(T t) { t % 1; } int f(T) { return 11; }
template <class T> int f(T) { return 5; }",
        with_rem!("f(acme::OS())"),
    ),
    (
        "trailing-requires",
        "template <class T> int f(T) requires requires(T t) { t % 1; } { return 11; }
template <class T> int f(T) { return 5; }",
        with_rem!("f(acme::OS())"),
    ),
    (
        "member-requires",
        "template <class T> struct C {
  int g() requires requires(T t) { t % 1; } { return 11; }
  int g() const { return 5; }
};",
        with_rem!("C<acme::OS>().g()"),
    ),
    (
        "if-constexpr",
        "template <class T> int f(T t) {
  if constexpr (requires { t % 1; }) return 11; else return 5;
}",
        with_rem!("f(acme::OS())"),
    ),
    (
        "noexcept",
        "template <class T> void g(T t) noexcept(requires { t % 1; }) { }
inline int f(OS o) { return noexcept(g(o)) ? 11 : 5; }",
        with_rem!("f(acme::OS())"),
    ),
    (
        "default-argument",
        "template <class T, class = decltype(T() % 1)> int f(T, int) { return 11; }
template <class T> int f(T, long) { return 5; }",
        with_rem!("f(acme::OS(), 0)"),
    ),
    (
        "signature",
        "template <class T> auto f(T t, int) -> decltype(t % 1) { return 11; }
template <class T> int f(T, long) { return 5; }",
        with_rem!("f(acme::OS(), 0)"),
    ),
    (
        "concept",
        "template <class T> concept rem = requires(T t) { t % 1; };
template <class T> int f(T) { return rem<T> ? 11 : 5; }",
        with_rem!("f(acme::OS())"),
    ),
    (
        "constrained",
        "template <class T> concept rem = requires(T t) { t % 1; };
template <rem T> int f(T) { return 11; }
template <class T> int f(T) { return 5; }",
        with_rem!("f(acme::OS())"),
    ),
    (
        "explicit",
        "template <class T> struct E { explicit(requires(T t) { t % 1; }) E(int) {} };
int f(E<OS>);
char f(...);",
        with_rem!("f(1) ? 1 : 0"),
    ),
    (
        "guide",
        "template <class T> struct G { int n; template <class U> G(U, long) : n(sizeof(T)) {} };
template <class T> G(T, long) -> G<char>;
template <class T> G(T t, int) -> G<decltype(void(t % 1), 0LL)>;",
        with_rem!("G(acme::OS(), 0).n"),
    ),
    (
        "constrained-guide",
        "template <class T> struct G { int n; template <class U> G(U, long) : n(sizeof(T)) {} };
template <class T> G(T, long) -> G<char>;
template <class T> requires requires(T t) { t % 1; } G(T t, int) -> G<long long>;",
        with_rem!("G(acme::OS(), 0).n"),
    ),
    (
        "friend",
        "template <class T> struct A {
  template <class U> friend auto h(A, U u, int) -> decltype(u % 1) { return 11; }
  template <class U> friend int h(A, U, long) { return 5; }
};
inline int f() { return h(A<int>(), OS(), 0); }",
        with_rem!("f()"),
    ),
    (
        "conversion",
        "struct C { template <class T, class = decltype(T() % 1)> operator T() const { return T(); } };
inline int f(OS) { return 11; }
inline int f(...) { return 5; }",
        with_rem!("f(acme::C())"),
    )
];

/// `t % 1` fails for an `OS`, and succeeds when the operator has moved in. In
/// each other place than the head of a partial specialization the selection is
/// recorded, and verify refuses, although only `never` uses it, which no command
/// compiles.
#[test]
fn lookup_that_starts_to_succeed_refuses() {
    let _back_out = back_out::back_out();
    let compiler = clang();
    for (tag, t, main) in STARTS {
        let own = "struct K { };\nint operator%(acme::OS, int);";
        let text = Text { w: "struct OS { };", t, own, main, policy: "" };
        let ran = text.run(&format!("starts-{tag}"), &compiler, "gnu++20", &[]);
        assert_eq!(ran.patch, "", "{}", ran.at);
        assert_eq!(counter(&ran, "sets_only"), 0, "{}", ran.at);
        let (_, findings) = judged(&ran, "/m.cpp");
        assert!(findings.iter().any(|(kind, _)| *kind == FindingKind::Changed), "{}", ran.at);
        assert!(rows(&ran.summary, "unconfirmed").is_empty(), "{}: {}", ran.at, ran.said);
        assert_eq!(value(&compiler, "gnu++20", &ran.root.join("src"), "-O0"), 3, "{}", ran.at);
    }
}

/// An assertion about the value does not hold in the image: it does not
/// compile, and no compiler is asked about its code.
#[test]
fn another_match_that_an_assertion_sees_refuses() {
    let _back_out = back_out::back_out();
    let main = with_match!("static_assert(acme::P<acme::OS>::v() == 3);\nint main() { return 3; }");
    for compiler in compilers() {
        let ran = Text { main, ..MATCH }.run("match-assert", &compiler, "c++17", &[]);
        assert_eq!(ran.patch, "", "{}", ran.at);
        assert!(rows(&ran.summary, "unconfirmed").is_empty(), "{}: {}", ran.at, ran.said);
        let stdout = fs::read_to_string(ran.root.join("stdout")).unwrap();
        let why = "src/m.cpp: diagnostic: static assertion failed";
        let first = stdout.lines().find(|line| line.starts_with("first rejected ")).unwrap();
        assert!(first.contains(why), "{first}");
    }
}

/// One file names the use in a function that nothing calls. It is not accepted, for
/// the match, whether or not the other file compiles the use (WP-908). A file
/// that does not name it has only the set, and it moves nothing by itself.
#[test]
fn wp908_another_match_is_refused_in_each_reader_that_names_it() {
    let _back_out = back_out::back_out();
    let a = "#include \"own.h\"\n#include \"dep/t.h\"\nint a(legacy::K) { return 1; }
inline int never() { return acme::P<acme::OS>::v(); }\n";
    let used = with_match!("int main() { return acme::P<acme::OS>::v(); }");
    let not_used = with_match!("int main() { return 3; }");
    for compiler in compilers() {
        let run = |tag, main| {
            let case = Text { main, ..MATCH }.case(tag, &[("a.cpp", a)]);
            case.run(&compiler, "c++17", &[ENGINE, CLOSED])
        };
        let ran = run("match-other", used);
        found_another(&ran, "/a.cpp", FOUND);
        found_another(&ran, "/m.cpp", "the operand 3 became 4");
        assert_eq!(value(&compiler, "c++17", &ran.root.join("src"), "-O0"), 3, "{}", ran.at);

        let ran = run("match-no-other", not_used);
        found_another(&ran, "/a.cpp", FOUND);
        let (counters, _) = judged(&ran, "/m.cpp");
        assert_eq!(counters.get("sets_only"), Some(&1), "{}", ran.at);
        assert_eq!(counters.get("found_differs"), Some(&0), "{}", ran.at);
    }
}

/// Without the comparison the row is what it was, a refusal: with
/// `--records-only`, and in a world that is not closed.
#[test]
fn row_is_never_accepted_without_the_comparison() {
    let _back_out = back_out::back_out();
    let compiler = clang();
    for (tag, options) in
        [("records", &[ENGINE, CLOSED, "--records-only"][..]), ("open", &[ENGINE][..])]
    {
        let ran = PUT.case(tag, &[]).run(&compiler, "c++17", options);
        assert_eq!(ran.patch, "", "{}", ran.at);
        let (counters, findings) = judged(&ran, "/m.cpp");
        assert_eq!(counters.get("sets_only"), Some(&1), "{}", ran.at);
        assert!(matches!(&findings[..], [(FindingKind::Changed, _)]), "{}: {findings:?}", ran.at);
        assert!(rows(&ran.summary, "emitted").is_empty(), "{}: {}", ran.at, ran.said);
    }
}

/// An iterator whose `!=` is a general template, and a range of it with the sum
/// 3.
const IT: &str = "struct It {
  const int *p;
  int operator*() const { return *p; }
  It &operator++() { ++p; return *this; }
};
template <class T> bool operator!=(const T &a, const T &b) { return a.p != b.p; }
struct R {
  int a[2] = {1, 2};
  It begin() const { return {a}; }
  It end() const { return {a + 2}; }
};";

/// A range-for writes no name for the operators that it calls. The front end has
/// one list for the statement and records what each instantiation selected
/// (WP-876). The list gains the operator that moves in.
const SUM: Text = Text {
    w: IT,
    t: "template <class C> int sum(const C &c) { int n = 0; for (const auto &x : c) n += x; return n; }",
    own: "struct K { int k; };\nbool operator!=(K a, K b) { return a.k != b.k; }",
    main: "int main() { int a[2] = {1, 2}; return acme::sum(a) + (legacy::K{1} != legacy::K{2}); }",
    policy: "",
};

/// The better match for two `It`: with it each loop ends at once.
const NE_OF_IT: &str = "bool operator!=(acme::It, acme::It) { return false; }";

/// [`refused_by_verify`] for a wrong program: moved by hand, it returns something
/// else.
fn selection_refused(ran: &Ran, compiler: &Compiler, standard: &str, before: i32) {
    refused_by_verify(ran, compiler, standard, before);
    let by_hand = ran.root.join("by-hand");
    fs::create_dir_all(by_hand.join("dep")).unwrap();
    for file in ["own.h", "m.cpp", "dep/w.h", "dep/t.h"] {
        let text = fs::read_to_string(ran.root.join("src").join(file)).unwrap();
        fs::write(by_hand.join(file), text.replace("legacy", "acme")).unwrap();
    }
    assert_ne!(value(compiler, standard, &by_hand, "-O0"), before, "{}", ran.at);
}

#[test]
fn range_for_list_is_released_by_equal_code() {
    let explicit = "template int acme::sum<int[2]>(const int (&)[2]);
int main() { int a[2] = {1, 2}; return acme::sum(a) + (legacy::K{1} != legacy::K{2}); }";
    for compiler in compilers() {
        for (main, class) in [(SUM.main, "not_known_compiled"), (explicit, "compiled_here")] {
            let ran = Text { main, ..SUM }.run(&format!("loop-{class}"), &compiler, "c++17", &[]);
            released(&ran, &compiler, "c++17", 4, class);
            let stdout = fs::read_to_string(ran.root.join("stdout")).unwrap();
            assert!(stdout.contains(" 2 movers, 0 stayers,"), "{}: {stdout}", ran.at);
        }
    }
}

#[test]
fn range_for_pattern_nobody_instantiates_is_listed() {
    let _back_out = back_out::back_out();
    let text = Text { main: "int main() { return legacy::K{1} != legacy::K{2}; }", ..SUM };
    for compiler in compilers() {
        let ran = text.run("loop-nobody", &compiler, "c++17", &[]);
        released(&ran, &compiler, "c++17", 1, "compiled_by_no_reader");
        let held = text.run("loop-nobody-held", &compiler, "c++17", &[HOLD]);
        left_out(&held, "--hold-unseen-rows: 1 row(s) that differ are not wholly in code");
    }
}

/// The program after the move would select the operator that moved.
#[test]
fn range_for_that_selects_a_gained_operator_refuses() {
    let _back_out = back_out::back_out();
    let main = "int main() { return acme::sum(acme::R()); }";
    for compiler in compilers() {
        let text = Text { own: NE_OF_IT, main, ..SUM };
        let ran = text.run("loop-selected", &compiler, "c++17", &[]);
        selection_refused(&ran, &compiler, "c++17", 3);
    }
}

/// The list of the statement is the only set of the pattern.
#[test]
fn range_for_as_the_only_site_has_a_relaxed_unit() {
    let t =
        "template <class C> int count(const C &c) { int n = 0; for (auto &x : c) ++n; return n; }";
    let main = "int main() { int a[2]; return acme::count(a) + (legacy::K{1} != legacy::K{2}); }";
    let ran = Text { t, main, ..SUM }.run("loop-only", &clang(), "c++17", &[]);
    released(&ran, &clang(), "c++17", 3, "not_known_compiled");
    let (counters, _) = judged(&ran, "/m.cpp");
    let counters: Vec<_> = counters.iter().map(|(name, n)| (&**name, *n)).collect();
    let statement = ("digest.relax.sites.statements", 1);
    assert_eq!(
        counters,
        [statement, ("found_differs", 0), ("gained", 1), ("refused", 1), ("sets_only", 1)],
        "{}",
        ran.at
    );
}

/// The iterators of [`IT`] with a member `!=`, and with free operators and free
/// `begin` and `end`: the rows are those of the first image. An operator that
/// moves in and is the better match changes them.
#[test]
fn member_and_adl_iterators_keep_their_rows() {
    let _back_out = back_out::back_out();
    let member = "struct It {
  const int *p;
  int operator*() const { return *p; }
  It &operator++() { ++p; return *this; }
  bool operator!=(const It &o) const { return p != o.p; }
};
struct R {
  int a[2] = {1, 2};
  It begin() const { return {a}; }
  It end() const { return {a + 2}; }
};";
    let free = "struct It { const int *p; };
int operator*(const It &i) { return *i.p; }
It &operator++(It &i) { ++i.p; return i; }
bool operator!=(const It &a, const It &b) { return a.p != b.p; }
struct R { int a[2] = {1, 2}; };
It begin(const R &r) { return {r.a}; }
It end(const R &r) { return {r.a + 2}; }";
    let better = [
        "bool operator!=(acme::It &, acme::It &) { return false; }",
        "bool operator!=(acme::It &, acme::It &) { return false; }",
        "int operator*(acme::It &) { return 5; }",
    ];
    let compiler = clang();
    for (tag, w, own) in
        [("member", member, better[0]), ("free", free, better[1]), ("deref", free, better[2])]
    {
        let main = "int main() { return acme::sum(acme::R()) + (legacy::K{1} != legacy::K{2}); }";
        let ran = Text { w, main, ..SUM }.run(&format!("loop-{tag}"), &compiler, "c++17", &[]);
        released(&ran, &compiler, "c++17", 4, "not_known_compiled");
        let main = "int main() { return acme::sum(acme::R()); }";
        let text = Text { w, own, main, ..SUM };
        let ran = text.run(&format!("loop-{tag}-changed"), &compiler, "c++17", &[]);
        selection_refused(&ran, &compiler, "c++17", 3);
    }
}

/// The operator that moves in hides the global `!=` from the list. Each loop
/// still selects that one, by ADL alone.
#[test]
fn range_for_operator_found_in_another_way_refuses() {
    let _back_out = back_out::back_out();
    let w = "}
struct It {
  const int *p;
  int operator*() const { return *p; }
  It &operator++() { ++p; return *this; }
};
inline bool operator!=(It a, It b) { return a.p != b.p; }
struct R {
  int a[2] = {1, 2};
  It begin() const { return {a}; }
  It end() const { return {a + 2}; }
};
namespace acme {";
    let main = "int main() { return acme::sum(R()) + (legacy::K{1} != legacy::K{2}); }";
    let ran = Text { w, main, ..SUM }.run("loop-how", &clang(), "c++17", &[]);
    refused_by_verify(&ran, &clang(), "c++17", 4);
}

/// From C++20 on the list has `==` too, for `!=` can be a rewritten one.
#[test]
fn range_for_list_at_cxx23() {
    let _back_out = back_out::back_out();
    let own = "struct K { int k; };\nbool operator==(K a, K b) { return a.k == b.k; }";
    let main =
        "int main() { int a[2] = {1, 2}; return acme::sum(a) + (legacy::K{1} != legacy::K{2}); }";
    let it = "struct It {
  const int *p;
  int operator*() const { return *p; }
  It &operator++() { ++p; return *this; }
};
template <class T> bool operator==(const T &a, const T &b) { return a.p == b.p; }
struct R {
  int a[2] = {1, 2};
  It begin() const { return {a}; }
  It end() const { return {a + 2}; }
};";
    let selected = "bool operator==(acme::It, acme::It) { return true; }";
    for compiler in compilers() {
        let ran = Text { own, main, ..SUM }.run("loop-23", &compiler, "gnu++23", &[]);
        released(&ran, &compiler, "gnu++23", 4, "not_known_compiled");
        let main = "int main() { return acme::sum(acme::R()); }";
        let text = Text { w: it, own: selected, main, ..SUM };
        let ran = text.run("loop-23-selected", &compiler, "gnu++23", &[]);
        selection_refused(&ran, &compiler, "gnu++23", 3);
    }
}

/// Places of a range-for over an [`IT`] range, each with the value 3.
const LOOPS: [Part; 9] = [
    Part {
        tag: "lambda",
        standard: "c++17",
        t: "template <class C> int f(const C &c) {
  return [&] { int n = 0; for (int x : c) n += x; return n; }();
}",
        main: "int main() { return acme::f(acme::R()); }",
        value: 3,
        row: Ok("not_known_compiled"),
    },
    Part {
        tag: "generic-lambda",
        standard: "c++17",
        t: "inline int f() {
  return [](const auto &c) { int n = 0; for (int x : c) n += x; return n; }(R());
}",
        main: "int main() { return acme::f(); }",
        value: 3,
        row: Ok("not_known_compiled"),
    },
    Part {
        tag: "member-initializer",
        standard: "c++17",
        t: "template <class C> struct A {
  C c;
  int m = [this] { int n = 0; for (int x : c) n += x; return n; }();
};",
        main: "int main() { return acme::A<acme::R>().m; }",
        value: 3,
        row: Err("place/namespace"),
    },
    Part {
        tag: "nested",
        standard: "c++17",
        t: "template <class C> int f(const C &c) {
  int n = 0;
  for (int x : c) for (int y : c) n += x * y;
  return n / 3;
}",
        main: "int main() { return acme::f(acme::R()); }",
        value: 3,
        row: Ok("not_known_compiled"),
    },
    Part {
        tag: "structured-binding",
        standard: "c++17",
        t: "struct P { int a, b; };
template <class C> int f(const C &c) {
  P p[1] = {{1, 0}};
  int n = 0;
  for (auto [a, b] : p) for (int x : c) n += a * x + b;
  return n;
}",
        main: "int main() { return acme::f(acme::R()); }",
        value: 3,
        row: Ok("not_known_compiled"),
    },
    Part {
        tag: "member-template",
        standard: "c++17",
        t: "template <class C> struct A {
  template <class D> int f(const D &d) { int n = 0; for (int x : d) n += x; return n; }
};",
        main: "int main() { return acme::A<int>().f(acme::R()); }",
        value: 3,
        row: Ok("not_known_compiled"),
    },
    Part {
        tag: "local-class",
        standard: "c++17",
        t: "template <class C> int f(const C &) {
  struct L { int g() { int n = 0; for (int x : C()) n += x; return n; } };
  return L().g();
}",
        main: "int main() { return acme::f(acme::R()); }",
        value: 3,
        row: Ok("not_known_compiled"),
    },
    Part {
        tag: "variable-template",
        standard: "c++17",
        t: "template <class C> int v = [] { int n = 0; for (int x : C()) n += x; return n; }();",
        main: "int main() { return acme::v<acme::R>; }",
        value: 3,
        row: Err("place/variable"),
    },
    Part {
        tag: "default-argument",
        standard: "c++17",
        t: "template <class C> int f(const C &, int m = [] { int n = 0; for (int x : C()) n += x; return n; }()) {
  return m;
}",
        main: "int main() { return acme::f(acme::R()); }",
        value: 3,
        row: Ok("not_known_compiled"),
    },
];

/// Wrong programs: the operator that moves in is selected in each of the loops.
#[test]
fn range_for_selection_refuses_wherever_the_loop_stands() {
    let _back_out = back_out::back_out();
    let compiler = clang();
    for Part { tag, standard, t, main, value, .. } in LOOPS {
        let text = Text { t, own: NE_OF_IT, main, ..SUM };
        let ran = text.run(&format!("loop-part-{tag}"), &compiler, standard, &[]);
        selection_refused(&ran, &compiler, standard, value);
    }
}

/// The same loops with an operator that none of them selects.
#[test]
fn range_for_is_released_or_held_wherever_it_stands() {
    let _back_out = back_out::back_out();
    let compiler = clang();
    for Part { tag, standard, t, main, value, row } in LOOPS {
        let ran =
            Text { t, main, ..SUM }.run(&format!("loop-same-{tag}"), &compiler, standard, &[]);
        released_or_held(&ran, &compiler, standard, value, row);
    }
}

/// An iterator with free operators, in a range with free `begin` and `end`.
const FREE_IT: &str = "struct It { const int *p; };
constexpr int operator*(const It &i) { return *i.p; }
template <class T> constexpr T &operator++(T &i) { ++i.p; return i; }
constexpr bool operator!=(const It &a, const It &b) { return a.p != b.p; }
struct R { int a[2] = {1, 2}; };
constexpr It begin(const R &r) { return {r.a}; }
template <class T> constexpr It end(const T &r) { return {r.a + 2}; }";

/// Wrong programs in which the loop, or what moves in, is of another kind: a
/// name, the header, what moves in, `main`, and what the program returns.
const OTHER_LOOPS: [(&str, &str, &str, &str, i32); 4] = [
    // A function that only a constant needs.
    (
        "constant",
        "template <class C> constexpr int f(const C &c) { int n = 1; for (int x : c) n += x; return n; }",
        "constexpr bool operator!=(acme::It &, acme::It &) { return false; }",
        "int main() { char a[acme::f(acme::R())]; return sizeof a; }",
        4,
    ),
    // The type of a result that only `sizeof` asks for.
    (
        "deduced-result",
        "template <class C> auto f(const C &c) { for (auto x : c) return x; __builtin_abort(); }",
        "char operator*(acme::It &) { return 1; }",
        "int main() { return sizeof(acme::f(acme::R())); }",
        4,
    ),
    // The end of the range, and not an operator; the list differs too.
    (
        "end",
        SUM.t,
        "struct K { };\nbool operator!=(K, K) { return true; }\nacme::It end(const acme::R &r) { return {r.a + 1}; }",
        "int main() { return acme::sum(acme::R()); }",
        3,
    ),
    (
        "increment",
        SUM.t,
        "acme::It &operator++(acme::It &i) { i.p += 2; return i; }",
        "int main() { return acme::sum(acme::R()); }",
        3,
    ),
];

#[test]
fn other_range_for_selections_refuse() {
    let _back_out = back_out::back_out();
    let compiler = clang();
    for (tag, t, own, main, value) in OTHER_LOOPS {
        let text = Text { w: FREE_IT, t, own, main, policy: "" };
        let ran = text.run(&format!("loop-other-{tag}"), &compiler, "c++17", &[]);
        selection_refused(&ran, &compiler, "c++17", value);
    }
}

/// The list stays strict in an operand that is not evaluated: no site stands
/// there. The row refuses, though nothing else is selected.
#[test]
fn range_for_list_in_an_unevaluated_operand_stays_strict() {
    let _back_out = back_out::back_out();
    let t = "template <class C> int f(const C &c) {
  return sizeof([](const auto &d) { for (auto x : d) return x; __builtin_abort(); }(c));
}";
    let main = "int main() { return acme::f(acme::R()) + (legacy::K{1} != legacy::K{2}); }";
    let compiler = clang();
    let ran = Text { t, main, ..SUM }.run("loop-operand", &compiler, "gnu++20", &[]);
    let not_admitted = "digest.relax.sites.stmt_not_admitted";
    refused_for(&ran, &compiler, "gnu++20", 5, (not_admitted, 2));
    assert_eq!(counter(&ran, &format!("{not_admitted}.excluded")), 2, "{}", ran.at);
}

/// `emit` in `f` is the lookup whose set differs, and `helper` one that does not.
/// What moves in is the better match for an `OS` only, and no `f` has one.
const UNSEEN: Text = Text {
    w: "struct OS { };
template <class T> int emit(T, long) { return 1; }
template <class T> int helper(T) { return 4; }",
    own: "int emit(acme::OS, int);",
    ..NO_TEXT
};

/// The text of `m.cpp` for [`UNSEEN`].
macro_rules! with_unseen {
    ($rest:literal) => {
        concat!("int legacy::emit(acme::OS, int) { return 2; }\n", $rest)
    };
}

const UNSEEN_ARGUMENT: &str =
    "template <class T> int f(T t, int n = emit(T(), 0)) { return n * 10 + helper(t); }";
const UNSEEN_BRANCH: &str = "template <class T> int f(T t) {
  if constexpr (sizeof(T) == 1) return emit(t, 0); else return helper(t);
}";

/// A lookup that no specialization selects at is a place of its own, although a
/// specialization with another lookup of the row is compiled here: a name, the
/// header, `main`, the value and the class.
const UNSEEN_LOOKUPS: [(&str, &str, &str, i32, &str); 7] = [
    (
        "default-argument",
        UNSEEN_ARGUMENT,
        with_unseen!("template int acme::f<int>(int, int);\nint main() { return acme::f(3, 0); }"),
        4,
        "compiled_by_no_reader",
    ),
    (
        "if-constexpr",
        UNSEEN_BRANCH,
        with_unseen!("template int acme::f<int>(int);\nint main() { return acme::f(3); }"),
        4,
        "compiled_by_no_reader",
    ),
    // The explicit instantiation has the operand, and no code has it.
    (
        "noexcept",
        "template <class T> int f(T t) noexcept(sizeof(emit(T(), 0)) == 4) { return helper(t); }",
        with_unseen!("template int acme::f<int>(int);\nint main() { return acme::f(3); }"),
        4,
        "not_known_compiled",
    ),
    (
        "member-initializer",
        "template <class T> struct C { int m = emit(T(), 0); C(T t) : m(helper(t)) { } };",
        with_unseen!("template struct acme::C<int>;\nint main() { return acme::C<int>(3).m; }"),
        4,
        "compiled_by_no_reader",
    ),
    // The lambda is a function of its own, and nothing says whether it is compiled.
    (
        "lambda",
        "template <class T> int f(T t) { auto l = [t] { return emit(t, 0); }; return helper(t); }",
        with_unseen!("template int acme::f<int>(int);\nint main() { return acme::f(3); }"),
        4,
        "not_known_compiled",
    ),
    // Two sets differ, and the one in the body is compiled.
    (
        "two",
        "template <class T> int f(T t, int n = emit(T(), 0)) { return n * 10 + emit(t, 0); }",
        with_unseen!("template int acme::f<int>(int, int);\nint main() { return acme::f(3, 0); }"),
        1,
        "compiled_by_no_reader",
    ),
    // Both are.
    (
        "two-compiled",
        "template <class T> int f(T t) { return emit(t, 0) * 10 + emit(t, 1); }",
        with_unseen!("template int acme::f<int>(int);\nint main() { return acme::f(3); }"),
        11,
        "compiled_here",
    ),
];

/// WP-799 §2: the row has the class of its worst lookup. The default mode
/// releases and lists it, and `--hold-unseen-rows` holds what is not compiled.
#[test]
fn a_lookup_that_no_command_compiles_is_a_place_of_its_own() {
    let _back_out = back_out::back_out();
    for compiler in compilers() {
        for (tag, t, main, value, class) in UNSEEN_LOOKUPS {
            let text = Text { t, main, ..UNSEEN };
            let ran = text.run(&format!("unseen-{tag}"), &compiler, "c++17", &[]);
            released(&ran, &compiler, "c++17", value, class);
            let held = text.run(&format!("unseen-{tag}-held"), &compiler, "c++17", &[HOLD]);
            if class == "compiled_here" {
                released(&held, &compiler, "c++17", value, class);
            } else {
                left_out(&held, "--hold-unseen-rows: 1 row(s) that differ are not wholly in code");
            }
        }
    }
}

/// The classes of the differing row in each reader of the image, by main file.
fn classes(ran: &Ran) -> Vec<(String, String)> {
    let class = |reader| {
        let [row] = rows(get_field(reader, "undecided").unwrap(), "differing") else {
            panic!("{}: {}", ran.at, ran.said)
        };
        let main = get_str(reader, "main").unwrap().rsplit('/').next().unwrap();
        (main.to_owned(), get_str(row, "class").unwrap().to_owned())
    };
    let mut found: Vec<_> = rows(&ran.summary, "emitted").iter().map(class).collect();
    found.sort();
    found
}

/// The lookup that one reader does not compile has the class of the reader that
/// does: compiled there, or not known to be. A reader that compiles the same
/// function without that lookup does not count.
#[test]
fn a_lookup_that_another_reader_compiles_has_its_class() {
    let _back_out = back_out::back_out();
    let branch = with_unseen!("template int acme::f<int>(int);\nint main() { return acme::f(3); }");
    let argument =
        with_unseen!("template int acme::f<int>(int, int);\nint main() { return acme::f(3, 0); }");
    let (other, no, open) =
        ("compiled_by_another_reader", "compiled_by_no_reader", "not_known_compiled");
    let programs = [
        ("char", UNSEEN_BRANCH, branch, "template int acme::f<char>(char);", [other, other]),
        ("same", UNSEEN_BRANCH, branch, "template int acme::f<int>(int);", [no, no]),
        ("use", UNSEEN_ARGUMENT, argument, "int b() { return acme::f(3); }", [open, open]),
    ];
    let compiler = clang();
    for (tag, t, main, b, [in_b, in_m]) in programs {
        // A reader is compared only if its code has a name that moves.
        let b = format!(
            "#include \"own.h\"\n#include \"dep/t.h\"\n{b}
int moves(acme::OS o) {{ return legacy::emit(o, 0); }}\n"
        );
        let case = Text { t, main, ..UNSEEN }.case(&format!("unseen-{tag}"), &[("b.cpp", &b)]);
        let ran = case.run(&compiler, "c++17", &[ENGINE, CLOSED]);
        moved(&ran, &compiler, "c++17", [4, 4]);
        let want = [("b.cpp", in_b), ("m.cpp", in_m)].map(|(f, c)| (f.to_owned(), c.to_owned()));
        assert_eq!(classes(&ran), want, "{}", ran.at);
        let held = case.run(&compiler, "c++17", &[ENGINE, CLOSED, HOLD]);
        assert_eq!(held.patch, "", "{}", held.at);
    }
}
