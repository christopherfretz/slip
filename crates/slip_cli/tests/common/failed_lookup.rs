//! Programs in which a class moves from `legacy` to `acme` and is an argument
//! of a lookup in a substitution that fails (`spec/digest.md` §2.5). The
//! lookup asks the namespaces of the class. If a read-only file opens `acme`
//! too, the two images write that namespace in two ways.
//!
//! GCC looks a name up where Clang, and so the front end, does not: behind an
//! operand that failed, and at the end of the unit, where it instantiates a
//! function that Clang needed earlier. So most programs here keep their value
//! with Clang and change it with GCC. The values are those of Clang 19, and
//! those that GCC 13 and GCC 14 both give, as exit codes.
//!
//! `verify/failed_lookup.rs` asks `slip verify`, and
//! `migrate_run/failed_lookup.rs` what a run publishes.

#![allow(dead_code, reason = "each runner uses a part")]

use std::fmt::Write as _;

/// What verify says when the attempt's own row is all that differs.
pub const ROW: &str = "derived_changed 1";
/// The same where the lookup is an argument of another call, or an operand beside
/// the one that failed. The front end's account of that attempt is not complete,
/// so it is indeterminate, and equal ones are verified by outcome only.
pub const CALL: &str = "unaccounted substitution/unaccounted 1";
/// The same words where the attempt's own form is the cause: a name stands behind
/// a qualifier that failed, as `type` in `typename V<decltype(hit(T()))>::type`.
/// Two equal ones are verified by outcome only. With Kiln WP-5247 such an attempt
/// has its account again, and says [`ROW`].
pub const BEHIND: &str = CALL;
/// A constraint that names something undeclared. Its row is never resolved, so
/// this says nothing of the namespaces: verify refuses without a second `acme`.
pub const UNRESOLVED: &str = "unaccounted substitution/row-unresolved 1";
pub const VERIFIED: &str = "verified";
pub const BY_OUTCOME: &str = "by outcome";

/// A program with one unit and one read-only header.
#[derive(Clone, Debug)]
pub struct Program {
    pub name: String,
    /// Each line that opens the destination has `acme` in it, and no other.
    pub dep: String,
    /// `HEADER` stands for the header's name.
    pub main: String,
    /// The value before the move, and after the whole of `legacy` moved.
    pub clang: [i32; 2],
    pub gcc: [i32; 2],
    /// What `slip verify` says of that image: `verified`, `by outcome`, or its
    /// reasons, each with the number of keys.
    pub said: &'static str,
}

impl Program {
    /// Another reason than [`BEHIND`].
    fn said(mut self, said: &'static str) -> Program {
        self.said = said;
        self
    }

    /// The value ends as `value` with every compiler.
    fn with_clang(mut self) -> Program {
        self.clang = self.gcc;
        self
    }

    /// The same without what opens the destination. The two images then write
    /// the namespaces of the class alike, and verify accepts.
    pub fn alone(&self) -> Program {
        let dep = self.dep.lines().filter(|l| !l.contains("acme"));
        let dep = dep.flat_map(|l| [l, "\n"]).collect();
        // Each of them has a name behind a qualifier that failed ([`BEHIND`]).
        let said = if self.said == UNRESOLVED { UNRESOLVED } else { BY_OUTCOME };
        // A function in `legacy` still counts before the move.
        let gcc = if self.gcc[0] == 7 { [7, 7] } else { self.gcc };
        Program { dep, clang: [7, 7], gcc, said, ..self.clone() }
    }
}

/// `K<int>` defines `flag`, which is declared before. `Any` takes everything.
const PRELUDE: &str = "struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
";
/// Each function that takes `const K<int> &` defines `flag` when it is tried.
const SEEN: &str = "namespace acme { int hit(const K<int> &); }\n";
const EMPTY: &str = "namespace acme { }\n";
const CLASS: &str = "namespace legacy { struct E { int v; }; }\n";
/// 50 if something defined `flag`.
const VALUE: &str = "constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
";
const INCLUDE: &str = "#include \"HEADER\"\n";
/// The operand `miss(T())` fails.
const SUM: &str = "miss(T()) + hit(T())";

/// `X<T>::v` is 9 if `expression` can be formed, else 7.
fn partial(expression: &str) -> String {
    format!(
        "template <class T, class U = void> struct X {{ static constexpr int v = 7; }};
template <class T> struct V {{ using type = void; }};
template <class T> struct X<T, typename V<decltype({expression})>::type> \
{{ static constexpr int v = 9; }};
"
    )
}

fn program(name: &str, dep: String, main: String, gcc: [i32; 2]) -> Program {
    let mut unit = main;
    unit.insert_str(0, INCLUDE);
    Program { name: name.to_owned(), dep, main: unit, clang: [7, 7], gcc, said: BEHIND }
}

/// The check `asked` behind the declarations `acme`.
fn asked(name: &str, acme: &str, asked: &str, gcc: [i32; 2]) -> Program {
    let dep = format!("{PRELUDE}{acme}{}", partial(asked));
    program(name, dep, format!("{CLASS}{VALUE}"), gcc)
}

/// A unit that asks for `f(legacy::E{})`, and includes the header a second
/// time behind it. GCC instantiates `f` at the end of the unit.
struct Late<'a> {
    name: &'a str,
    /// What the check asks.
    asked: &'a str,
    /// What the first inclusion declares before the check.
    first: &'a str,
    /// What uses the check, and how the unit calls it.
    user: [&'a str; 2],
    /// What the unit declares before it calls that.
    owned: &'a str,
    /// What the second inclusion declares.
    second: &'a str,
    /// What the unit declares behind that.
    last: &'a str,
}

const FUNCTION: &str = "template <class T> constexpr int f(T) { return X<T>::v; }";
const LATE: Late<'static> = Late {
    name: "",
    asked: "hit(T())",
    first: "",
    user: [FUNCTION, "f(legacy::E{})"],
    owned: "",
    second: "namespace acme { int hit(Any); }",
    last: "",
};

impl Late<'_> {
    fn program(self, gcc: [i32; 2]) -> Program {
        let Late { name, asked, first, user: [user, call], owned, second, last } = self;
        let check = partial(asked);
        let dep =
            format!("#ifndef SECOND\n{PRELUDE}{first}\n{check}{user}\n#else\n{second}\n#endif\n");
        let main = format!(
            "{CLASS}{owned}int run() {{ return {call}; }}
#define SECOND
{INCLUDE}{last}int main() {{ return run(); }}
"
        );
        program(name, dep, main, gcc)
    }
}

/// A function that is declared behind the use, by what uses the check.
/// Clang 7 and 7, GCC 7 and 9; both 7 and 9 for `plain` and `destructor`.
pub fn declared_behind_the_use() -> Vec<Program> {
    let user = |name, user| Late { name, user, ..LATE }.program([7, 9]);
    let nested = "template <class T> constexpr int g(T) { return X<T>::v; }
template <class T> constexpr int f(T t) { return g(t); }";
    let member = "template <class T> struct S { constexpr int f() const { return X<T>::v; } };";
    let template = "struct M { template <class T> constexpr int f(T) const { return X<T>::v; } };";
    let friend = "template <class T> struct S { friend constexpr int f(S) { return X<T>::v; } };";
    let conversion =
        "template <class T> struct S { constexpr operator int() const { return X<T>::v; } };";
    let plain = "template <class T> int f(T) { return X<T>::v; }";
    let destructor = "template <class T> struct S { int *p; constexpr S(int *q) : p(q) { } \
                      ~S() { *p = X<T>::v; } };";
    let destroy = "[] { int r = 0; { S<legacy::E> s(&r); } return r; }()";
    // C++20 has a virtual constexpr function.
    let overrides = "template <class T> struct S \
                     { constexpr virtual int f() const { return X<T>::v; } };";
    let equal = "namespace acme { bool operator==(Any, Any); }";
    let explicit = "template int f<legacy::E>(legacy::E);\n";
    // The bodies and what calls them changed, and the match has no account.
    let run = "derived_changed 4, unaccounted substitution/unaccounted 1";
    let two = "namespace other { template <class T> struct O { }; }\nusing other::O;\n";
    vec![
        user("function", LATE.user),
        Late { name: "comparison", asked: "T() == T()", second: equal, ..LATE }.program([7, 9]),
        user("nested", [nested, "f(legacy::E{})"]),
        user("member", [member, "S<legacy::E>{}.f()"]),
        user("member_template", [template, "M{}.f(legacy::E{})"]),
        user("friend", [friend, "f(S<legacy::E>{})"]),
        user("conversion", [conversion, "S<legacy::E>{}"]),
        user("address", [FUNCTION, "(&f<legacy::E>)(legacy::E{})"]),
        user("plain", [plain, "f(legacy::E{})"]).with_clang().said(run),
        user("destructor", [destructor, destroy]).with_clang().said(run),
        user("virtual", [overrides, "S<legacy::E>{}.f()"]),
        Late { name: "explicit", owned: explicit, ..LATE }.program([7, 9]),
        // `other` and the namespace of `legacy::E` are both looked up. No row names
        // the class `O<legacy::E>`, which the lookup completes (Kiln WP-6366).
        // The changed row comes back with Kiln WP-6780 and WP-5247 ([`BEHIND`]).
        Late { name: "two_namespaces", first: two, user: [FUNCTION, "f(O<legacy::E>{})"], ..LATE }
            .program([7, 9])
            .said(CALL),
    ]
}

/// The unit itself declares the function in `acme`, behind the use. Clang 7
/// and 7, GCC 7 and 9. Verify needs `enumerate` to pair that declaration;
/// without it, it refuses for the declaration.
pub fn declared_by_the_unit() -> Program {
    let last = "namespace acme { int hit(Any); }\n";
    Late { name: "owned", second: "", last, ..LATE }.program([7, 9])
}

/// The same, by how the function gets into the namespace. Clang 7 and 7, GCC 7
/// and 9.
pub fn ways_into_the_namespace() -> Vec<Program> {
    let by = |name, first, second| Late { name, first, second, ..LATE }.program([7, 9]);
    let inline = "namespace acme { inline namespace v1 { int hit(Any); } }";
    let inlines =
        "namespace acme { inline namespace v1 { inline namespace v2 { int hit(Any); } } }";
    let using = "namespace more { int hit(Any); }\nnamespace acme { using more::hit; }";
    let template = "namespace more { template <class U> int hit(U); }
namespace acme { using more::hit; }";
    let hidden = "namespace acme { struct H { friend int hit(Any); }; }\n";
    let of_template = "namespace acme { template <class T> struct R \
                       { friend int hit(Any) { return 1; } }; }\n";
    let instantiated = "template struct acme::R<int>;\nnamespace acme { int hit(Any); }";
    vec![
        by("template", "", "namespace acme { template <class T> int hit(T); }"),
        by("inline_namespace", "", inline),
        by("two_inline_namespaces", "", inlines),
        by("using_declaration", "", using),
        by("using_declaration_of_a_template", "", template),
        by("global_using_declaration", "", "int hit(Any);\nnamespace acme { using ::hit; }"),
        by("extern_c", "", "namespace acme { extern \"C\" { int hit(Any); } }"),
        by("linkage_block", "", "extern \"C++\" { namespace acme { int hit(Any); } }"),
        // Nothing finds a hidden friend, until the namespace declares it.
        by("friend", "", "namespace acme { struct H { friend int hit(Any); }; int hit(Any); }"),
        by("friend_made_visible", hidden, "namespace acme { int hit(Any); }"),
        by("friend_of_a_template", of_template, instantiated)
            .said("unaccounted effects/injected-friend 1, unaccounted substitution/unaccounted 1"),
    ]
}

/// The function is behind an operand that failed. Clang 7 and 7, GCC 7 and 50.
pub fn behind_a_failed_operand() -> Vec<Program> {
    let wrap = "template <class U> auto wrap(U u) -> decltype(hit(u));\n";
    let hit = "template <class U> using al = decltype(hit(U()));\n";
    let miss = "template <class U> using al = decltype(miss(U()));\n";
    let extern_c = "namespace acme { extern \"C\" { int hit(const K<int> &); } }\n";
    let inline = "namespace acme { inline namespace v1 { int hit(const K<int> &); } }\n";
    let using =
        "namespace more { int hit(const K<int> &); }\nnamespace acme { using more::hit; }\n";
    let seen = |first: &str| format!("{first}{SEEN}");
    let clause = "template <class T> constexpr int h(int) \
                  requires requires { miss(T()) + hit(T()); } { return 9; }
template <class T> constexpr int h(...) { return 7; }
template <class T> struct X { static constexpr int v = h<T>(0); };
";
    let concept = "template <class T> concept A = requires { miss(T()) + hit(T()); };
template <class T> struct X { static constexpr int v = A<T> ? 9 : 7; };
";
    let constraint = |name, check| {
        let dep = format!("{PRELUDE}{SEEN}{check}");
        program(name, dep, format!("{CLASS}{VALUE}"), [7, 50]).said(UNRESOLVED)
    };
    let by = |name, acme: &str, expression| asked(name, acme, expression, [7, 50]).said(CALL);
    vec![
        by("sum", SEEN, SUM),
        by("comparison", SEEN, "(T() == T()) + hit(T())"),
        by("call", &seen(wrap), "miss(T()) + wrap(T())"),
        by("alias", &seen(hit), "miss(T()) + al<T>()"),
        by("argument_after_alias", &seen(miss), "sink(al<T>(), hit(T()))").said(ROW),
        by("argument", SEEN, "sink(miss(T()), hit(T()))"),
        by("construction", SEEN, "int(miss(T())) + int(hit(T()))"),
        by("condition", SEEN, "miss(T()) ? hit(T()) : 0"),
        by("third", SEEN, "miss(T()) + T() + hit(T())"),
        by("third_of_comma", SEEN, "flag(Tag{}) , miss(T()) , hit(T())"),
        by("third_argument", SEEN, "sink(miss(T()), T(), hit(T()))"),
        by("extern_c", extern_c, SUM),
        by("inline_namespace", inline, SUM),
        by("using_declaration", using, SUM),
        constraint("requires_clause", clause),
        constraint("concept", concept),
    ]
}

/// The operators that two enumerators have built in. The first eight take a
/// scoped enumeration.
const BINARY: [&str; 20] = [
    "==", "!=", "<", ">", "<=", ">=", ",", "<=>", "&&", "||", "+", "-", "*", "/", "%", "&", "|",
    "^", "<<", ">>",
];
/// The first takes a scoped one.
const UNARY: [&str; 5] = ["&", "!", "-", "+", "~"];

/// The front end takes the built-in operator, and the check fails behind it.
/// GCC looks the operator up in the namespaces too. `acme` has them all, or is
/// empty. Two units hold a check for each operator that scoped enumerators have,
/// and one for each that plain ones have. The reason counts the checks.
/// The value is 50 if every operator was tried, and 7 if none was. Clang 7 and
/// 7, GCC 7 and 50; with an empty `acme` 7 and 7 for both.
pub fn built_in_operators(empty: bool) -> Vec<Program> {
    let unit = |name, kind, binary: &[&'static str], unary: &[&'static str], said| {
        let binary = binary.iter().map(|o| (*o, true));
        let operators: Vec<_> = binary.chain(unary.iter().map(|o| (*o, false))).collect();
        let count = operators.len();
        let asks_spaceship = operators.contains(&("<=>", true));
        let (mut flags, mut members, mut checks) = (String::new(), String::new(), String::new());
        let (mut sum, mut seen) = ("0".to_owned(), "0".to_owned());
        for (n, (operator, binary)) in operators.into_iter().enumerate() {
            let class = format!("const K<{n}> &");
            let (asked, parameters) = if binary {
                (format!("lv<T>() {operator} lv<T>()"), format!("{class}, {class}"))
            } else {
                (format!("{operator}lv<T>()"), class)
            };
            writeln!(flags, "constexpr int flag(Tag<{n}>);").unwrap();
            if !empty {
                write!(members, "bool operator{operator}({parameters}); ").unwrap();
            }
            writeln!(
                checks,
                "template <class T, class U = void> struct X{n} {{ static constexpr int v = 7; }};
template <class T> struct X{n}<T, typename V<decltype({asked}), typename Box<T>::nope>::type> \
{{ static constexpr int v = 9; }};"
            )
            .unwrap();
            write!(sum, " + X{n}<legacy::E>::v").unwrap();
            write!(seen, " + __builtin_constant_p(flag(Tag<{n}>{{}}))").unwrap();
        }
        let include = if asks_spaceship { "#include <compare>\n" } else { "" };
        let dep = format!(
            "{include}template <int N> struct Tag {{ }};
{flags}template <int N> struct K {{ friend constexpr int flag(Tag<N>) {{ return 1; }} }};
template <class T> struct Box {{ }};
template <class T> T &lv();
namespace acme {{ {members}}}
template <class... T> struct V {{ using type = void; }};
{checks}"
        );
        let main = format!(
            "namespace legacy {{ {kind} E {{ a }}; }}
constexpr int sum = {sum};
constexpr int seen = {seen};
constexpr int value = sum != 7 * {count} ? 1 : seen == 0 ? 7 : seen == {count} ? 50 : 2;
int main() {{ return value; }}
"
        );
        program(name, dep, main, [7, if empty { 7 } else { 50 }]).said(said)
    };
    vec![
        // The first is C++17. The others have `<=>`, and need C++20.
        unit(
            "comparisons",
            "enum class",
            &BINARY[..6],
            &[],
            "unaccounted substitution/unaccounted 6",
        ),
        unit(
            "scoped",
            "enum class",
            &BINARY[6..8],
            &UNARY[..1],
            "unaccounted substitution/unaccounted 3",
        ),
        unit("plain", "enum", &BINARY, &UNARY, "unaccounted substitution/unaccounted 25"),
    ]
}

/// `depth` levels of using-directives, two at each.
fn directives(depth: usize) -> String {
    let mut text = format!(
        "namespace z {{ struct Q {{ }}; int hit(Q); }}
namespace a{depth} {{ using namespace z; }} namespace b{depth} {{ using namespace z; }}
"
    );
    for n in (0..depth).rev() {
        let next = n + 1;
        for name in ["a", "b"] {
            writeln!(
                text,
                "namespace {name}{n} {{ using namespace a{next}; using namespace b{next}; }}"
            )
            .unwrap();
        }
    }
    text + "using namespace a0; using namespace b0;\n"
}

/// A lookup that many using-directives lead to. At 18 levels the front end
/// does not say which of them lead to a declaration (an incomplete route set),
/// and at 3 it does. A candidate that is tried and lost instantiates a class,
/// and that defines `probe` or puts `St<int>` before `St<long>`. All compilers
/// 7 and 50; with an empty `acme` 7 and 7. GCC 13 does not link `order`.
pub fn many_routes() -> Vec<Program> {
    let probe = "extern \"C\" [[gnu::weak]] int probe();
template <class T> struct W { friend int probe() { return 1; } };
";
    let probed = "constexpr int x = X<legacy::E>::v;
int main() { int (*volatile p)() = probe; return p ? 50 : x; }
";
    let order = "template <class T> struct St { static const int v; };
template <class T> [[gnu::used, gnu::section(\"tab\")]] const int St<T>::v = \
sizeof(T) == 4 ? 50 : 7;
template <class T> struct W { char c[&St<T>::v ? 1 : 2]; };
";
    let ordered = "constexpr int x = X<legacy::E>::v;
auto *b = &St<long>::v;
int size = sizeof(W<int>);
extern \"C\" const int __start_tab[];
int main() { return x == 7 ? __start_tab[0] : x; }
";
    let seen = "namespace acme { int hit(const W<int> &); }\n";
    let by = |name, depth, [first, last]: [&str; 2], acme| {
        let dep = format!("{PRELUDE}{}{first}{acme}{}", directives(depth), partial("hit(T())"));
        program(name, dep, format!("{CLASS}{last}"), [7, if acme == EMPTY { 7 } else { 50 }])
    };
    // Only the moved image instantiates the friend that defines `probe`.
    // That row is undecided in the moved image: the candidate completes `W<int>`,
    // which no row names (Kiln WP-6366). It is a changed row again with Kiln
    // WP-6780 and WP-5247 ([`BEHIND`]).
    let friend = "derived_only_post 1, unaccounted effects/injected-friend 1, \
                  unaccounted substitution/unaccounted 1";
    vec![
        by("incomplete", 18, [probe, probed], seen).with_clang().said(friend),
        by("incomplete_order", 18, [order, ordered], seen).with_clang().said(CALL),
        by("complete", 3, [probe, probed], seen).with_clang().said(friend),
        by("complete_order", 3, [order, ordered], seen).with_clang().said(CALL),
        by("incomplete_empty", 18, [probe, probed], EMPTY),
        by("incomplete_order_empty", 18, [order, ordered], EMPTY),
    ]
}

/// A class of `legacy::in`, reached through `legacy::E`.
const INNER: &str = "namespace legacy { namespace in { struct F { }; }
struct E { int v; using Q = in::F; in::F q; }; }
";

fn inner(name: &str, acme: &str, expression: &str, gcc: [i32; 2]) -> Program {
    let dep = format!("{PRELUDE}{acme}{}", partial(expression));
    program(name, dep, format!("{INNER}{VALUE}"), gcc)
}

/// A class that is completed behind the use, with the base `base`.
fn completed(name: &str, [first, second]: [&str; 2], class: [&str; 3], gcc: [i32; 2]) -> Program {
    let [declared, space, base] = class;
    let check = partial("hit(T())");
    let dep =
        format!("#ifndef SECOND\n{PRELUDE}{first}{check}{FUNCTION}\n#else\n{second}\n#endif\n");
    let main = format!(
        "{declared}extern {space}::E *e;
int run() {{ return f(e); }}
#define SECOND
{INCLUDE}namespace {space} {{ struct E : {base} {{ }}; }}
{space}::E *e = nullptr;
int main() {{ return run(); }}
"
    );
    program(name, dep, main, gcc)
}
const INNER_BASE: [&str; 3] =
    ["namespace legacy { namespace in { struct B { }; } struct E; }\n", "legacy", "in::B"];

/// The function is in another namespace of the move than the class the row
/// names. Clang 7 and 7, GCC 7 and 50, for `completed_base` 7 and 9.
pub fn another_namespace_of_the_move() -> Vec<Program> {
    let hit = "namespace acme { namespace in { int hit(const K<int> &); } }\n";
    let equal = "namespace acme { namespace in { bool operator==(const K<int> &, \
                 const K<int> &); } }\n";
    let outer = "namespace acme { int hit(const K<int> &); namespace in { } }\n";
    let late = "namespace acme { namespace in { int hit(Any); } }";
    let by = |name, acme, expression| inner(name, acme, expression, [7, 50]).said(CALL);
    vec![
        by("nested_type", hit, "miss(T()) + hit(typename T::Q())"),
        by("nested_type_after_comparison", hit, "(T() == T()) + hit(typename T::Q())"),
        by("member", hit, "miss(T()) + hit(T().q)"),
        by("member_argument", hit, "sink(miss(T()), hit(T().q))"),
        by("member_comparison", equal, "(T() == T()) || (T().q == T().q)"),
        by("outer", outer, "miss(typename T::Q()) + hit(T())"),
        completed("completed_base", ["", late], INNER_BASE, [7, 9]),
    ]
}

/// `E` of `legacy` with a class of `legacy2`.
const SECOND_CLASS: &str = "namespace legacy2 { struct F { }; }
namespace legacy { struct E { int v; using Q = legacy2::F; }; }
";

fn second_line(name: &str, acme: &str, gcc: [i32; 2]) -> Program {
    let dep = format!("{PRELUDE}{acme}{}", partial("miss(T()) + hit(typename T::Q())"));
    program(name, dep, format!("{SECOND_CLASS}{VALUE}"), gcc).said(CALL)
}

/// Programs that also move `legacy2` to `acme2`, so with two `relocate` lines.
/// `slip migrate run` takes one pair of names. The function is in `acme2`:
/// Clang 7 and 7, GCC 7 and 50 (`completed_base` 7 and 9), and refused only if
/// the dependency opens `acme` as well. `empty` is right.
pub fn second_destination() -> Vec<Program> {
    let hit = "namespace acme2 { int hit(const K<int> &); }\n";
    let base = [
        "namespace legacy2 { struct B { }; }\nnamespace legacy { struct E; }\n",
        "legacy",
        "legacy2::B",
    ];
    vec![
        second_line("both_opened", &format!("{EMPTY}{hit}"), [7, 50]),
        completed("completed_base", [EMPTY, "namespace acme2 { int hit(Any); }"], base, [7, 9]),
        // Known wrong: GCC looks a name up where Clang does not.
        second_line("second_opened", hit, [7, 50]).said(BY_OUTCOME),
        second_line("empty", "namespace acme { }\nnamespace acme2 { }\n", [7, 7]),
    ]
}

/// The function is in the namespace that the class leaves, and the dependency
/// opens `acme` too. Clang 7 and 7, GCC 50 and 7, for the late forms 9 and 7.
pub fn the_namespace_the_class_leaves() -> Vec<Program> {
    let hit = "namespace legacy { int hit(const K<int> &); }\n";
    let class = "namespace acme { struct Q { }; }\n";
    let using =
        "namespace more { int hit(const K<int> &); }\nnamespace legacy { using more::hit; }\n";
    let template = "namespace legacy { template <class U = int> int hit(const K<int> &); }\n";
    let by = |name, first: &str, acme: &str, expression| {
        asked(name, &format!("{first}{acme}"), expression, [50, 7]).said(CALL)
    };
    let late =
        |name, asked, second| Late { name, asked, first: EMPTY, second, ..LATE }.program([9, 7]);
    let late_using = "namespace more { int hit(Any); }\nnamespace legacy { using more::hit; }";
    vec![
        by("sum", hit, EMPTY, SUM),
        by("comparison", hit, EMPTY, "(T() == T()) + hit(T())"),
        by("argument", hit, EMPTY, "sink(miss(T()), hit(T()))"),
        by("class_in_the_destination", hit, class, SUM),
        by("using_declaration", using, EMPTY, SUM),
        by("template", template, EMPTY, SUM),
        late("late", "hit(T())", "namespace legacy { int hit(Any); }"),
        late("late_comparison", "T() == T()", "namespace legacy { bool operator==(Any, Any); }"),
        late("late_template", "hit(T())", "namespace legacy { template <class U> int hit(U); }"),
        late("late_using_declaration", "hit(T())", late_using),
    ]
}

/// KNOWN WRONG, a stated limit: verify accepts 8 of these 17 images, and the values
/// change with GCC, which looks a name up where Clang does not. No row that
/// differs records that lookup. The others are refused since Kiln WP-5745: an
/// operand beside the one that failed, or a name behind a failed qualifier, has
/// no account. Clang 7 and 7. One more is `second_opened` of
/// [`second_destination`]. The table is in `spec/verify.md` §4.
pub fn known_wrong() -> Vec<Program> {
    // GCC 50 and 7, and 9 and 7: nothing opens `acme`.
    let source = asked("source", "namespace legacy { int hit(const K<int> &); }\n", SUM, [50, 7]);
    let late = "namespace legacy { int hit(Any); }";
    let late = Late { name: "source_late", second: late, ..LATE }.program([9, 7]);
    // GCC 7 and 9. The function is declared before the use, but `E` is completed
    // behind it. Only then its base brings `acme`, and the attempt has no base.
    let class = "namespace legacy { struct B { }; }\nnamespace other { struct E; }\n";
    let first = ["namespace acme { int hit(Any); }\n", ""];
    let base = completed("other_class", first, [class, "other", "legacy::B"], [7, 9]);
    let mut programs = vec![source, late, base];
    programs.extend(checks_that_flip("", LATE.second));
    programs.extend(behind_a_failure_no_row_shows());
    programs.extend(explicit_constructor());
    programs.push(ordinary_lookup());
    let said = |p: &Program| match &*p.name {
        // KNOWN WRONG and accepted. The two images have the same attempt, and it
        // has no account.
        "source" | "source_late" | "other_class" | "ordinary_lookup" => BY_OUTCOME,
        "later_class" | "later_alias" | "alias" | "alias_and_call" | "class_default" => ROW,
        "return_type" => "unaccounted substitution/unaccounted 2",
        "array_bound" | "template_default" | "noexcept" => CALL,
        _ => VERIFIED,
    };
    programs.into_iter().map(|p| Program { said: said(&p), ..p }).collect()
}

/// The function is in the destination, behind an operand that failed. The
/// operand failed in an attempt of its own, or the check is itself a deduction.
/// GCC 7 and 50.
fn behind_a_failure_no_row_shows() -> Vec<Program> {
    let alias = "template <class U> using al = decltype(miss(U()));\n";
    let wrap = "template <class U> auto wrap(U u) -> decltype(hit(u));\n";
    let class =
        "template <class U, class Z = decltype(miss(U()))> struct D { using type = int; };\n";
    let by =
        |name, first: &str, expression| asked(name, &format!("{SEEN}{first}"), expression, [7, 50]);
    // `X<T>::v` is 9 if the first `h` can be called, else 7.
    let deduced = |name, first| {
        let check = "template <class T> constexpr char (&h(...))[7];
template <class T> struct X { static constexpr int v = sizeof(h<T>(0)); };
";
        let dep = format!("{PRELUDE}{SEEN}{first}{check}");
        program(name, dep, format!("{CLASS}{VALUE}"), [7, 50])
    };
    let result = "template <class T> auto g(T) -> decltype(miss(T()) + hit(T()));
template <class T> constexpr char (&h(int, decltype(g(T())) * = 0))[9];
";
    let bound = "template <class T> constexpr auto h(int) \
                 -> char (&)[sizeof(miss(T()) + hit(T())) + 9];\n";
    let default = "template <class T, class U = decltype(miss(T()) + hit(T()))> \
                   constexpr char (&h(int))[9];\n";
    let noexcept = "template <class T> constexpr char \
                    (&h(int, char (*)[noexcept(miss(T()) + hit(T())) + 1] = 0))[9];\n";
    vec![
        by("alias", alias, "al<T>() + hit(T())"),
        by("alias_and_call", &format!("{alias}{wrap}"), "al<T>() + wrap(T())"),
        by("class_default", class, "(typename D<T>::type(), hit(T()))"),
        deduced("return_type", result),
        deduced("array_bound", bound),
        deduced("template_default", default),
        deduced("noexcept", noexcept),
    ]
}

/// Checks that another answer of the lookup turns. The lookup is in a deduction,
/// in a plain function, or in an attempt that another one asks for. The dependency
/// declares the function before the use (`first`) or behind it (`second`).
/// GCC 7 and 9.
fn checks_that_flip(first: &str, second: &str) -> [Program; 4] {
    let deduction = "template <class T> constexpr auto g(T t, int) -> decltype(hit(t), 9) \
                     { return 9; }
template <class T> constexpr int g(T, long) { return 7; }
template <class T> constexpr int f(T t) { return g(t, 0); }";
    let requires = "template <class T> constexpr int f(T t) \
                    { if constexpr (requires { hit(t); }) return 9; else return 7; }";
    let class = "template <class U, class Z = void> struct Y { };
template <class U> struct Y<U, decltype(void(hit(U())))> { using type = int; };";
    let alias = "template <class U> using al = decltype(hit(U()));";
    let by = |name, form: &str, asked, user| {
        let first = &format!("{first}\n{form}");
        Late { name, asked, first, user: [user, LATE.user[1]], second, ..LATE }.program([7, 9])
    };
    [
        by("deduction", "", LATE.asked, deduction),
        by("requires", "", LATE.asked, requires),
        by("later_class", class, "typename Y<T>::type()", FUNCTION),
        by("later_alias", alias, "al<T>()", FUNCTION),
    ]
}

/// Wrong with every compiler, 7 and 9: the same checks, but the function is
/// declared before the use, so that Clang finds it too. Verify refuses them.
pub fn declared_before_the_use() -> Vec<Program> {
    let changed = checks_that_flip(LATE.second, "").map(Program::with_clang);
    let said = |p: &Program| match &*p.name {
        // The match of `X` has no account ([`BEHIND`]).
        "later_class" | "later_alias" => {
            "derived_changed 6, unaccounted substitution/unaccounted 1"
        }
        _ => "derived_changed 2",
    };
    changed.map(|p| Program { name: format!("{}_first", p.name), said: said(&p), ..p }).into()
}

/// A list `{}` meets a candidate of the destination that it reaches only by an
/// explicit constructor. GCC counts it, and the call is ambiguous: 7 and 50.
/// Clang drops it. The first is C++20.
fn explicit_constructor() -> [Program; 2] {
    let constraint = "template <class T> constexpr int g(T x) \
                      { if constexpr (requires { k({}, x); }) return 7; else return 50; }";
    let deduction = "template <class T> constexpr auto h(T x, int) -> decltype(k({}, x)) \
                     { return 7; }
template <class T> constexpr int h(T, long) { return 50; }
template <class T> constexpr int g(T x) { return h(x, 0); }";
    [("explicit_constraint", constraint), ("explicit_deduction", deduction)].map(|(name, check)| {
        let dep = "struct X { explicit constexpr X() { } };
struct Y { constexpr Y() { } };
namespace acme { constexpr int k(X, int) { return 9; } }
";
        let main = format!(
            "namespace legacy {{
constexpr int k(Y, int) {{ return 7; }}
{check}
}}
int main() {{ return legacy::g(0); }}
"
        );
        program(name, dep.to_owned(), main, [7, 50])
    })
}

/// The check moves, and its argument does not. Ordinary lookup finds the
/// function of the destination, behind an operand that failed. GCC 7 and 50.
fn ordinary_lookup() -> Program {
    let main = format!(
        "struct G {{ int v; }};
namespace legacy {{
{}}}
constexpr int x = legacy::X<G>::v;
constexpr int value = __builtin_constant_p(flag(Tag{{}})) ? 50 : x;
int main() {{ return value; }}
",
        partial(SUM)
    );
    program("ordinary_lookup", format!("{PRELUDE}{SEEN}"), main, [7, 50])
}

/// Wrong with every compiler. A candidate is tried and lost, and that
/// instantiates `KS<int>`. Only then `St<int>::v` is defined, whose initializer
/// has a side effect. The move adds the candidate (7 and 50) or loses it (50 and
/// 7). Verify refuses both, because one image only defines `St<int>::v`. In
/// the first the match is undecided too: no row names `KS<int>` (Kiln WP-6366,
/// until WP-6780), and a name stands behind a failed qualifier ([`BEHIND`]).
pub fn a_trial_with_a_side_effect() -> Vec<Program> {
    let start = |name, space: &str, check: &str, main: String, values| {
        let dep = format!(
            "inline int n = 7;
template <class T> struct St {{ static int v; }};
template <class T> int St<T>::v = (n = 50);
template <class T> struct KS {{ char c[&St<T>::v ? 1 : 2]; }};
template <class T> struct Box {{ }};
namespace {space} {{ int hit(const KS<int> &); }}
{check}"
        );
        Program { clang: values, ..program(name, dep, main, values) }
    };
    let moved = partial("hit(T())");
    let ordinary = format!(
        "struct G {{ int v; }};
namespace legacy {{
int hit(...);
{moved}}}
constexpr int x = legacy::X<G>::v;
int main() {{ return x == 9 ? n : 1; }}
"
    );
    let check = format!("int hit(...);\n{}", partial("(hit(T()), typename Box<T>::nope())"));
    let source = format!(
        "{CLASS}constexpr int x = X<legacy::E>::v;
int main() {{ return x == 7 ? n : 1; }}
"
    );
    vec![
        start("ordinary_lookup_start", "acme", "", ordinary, [7, 50])
            .said("derived_only_post 1, unaccounted substitution/unaccounted 1"),
        start("source_start", "legacy", &check, source, [50, 7]).said("derived_only_pre 1"),
    ]
}

/// The initializer of a `constexpr` variable asks whether `f()` is a constant,
/// and `f` is defined behind the first use. Clang says yes and GCC says no, and
/// each keeps its answer. In `two_values` nothing moves: Clang 11, GCC 0. In
/// `two_values_moved` the move brings the check to such an `f`: Clang 0 and 11,
/// GCC 0 and 0. Verify refuses that, because the name finds another function.
pub fn two_values_of_a_constant() -> [Program; 2] {
    let check = "template <class T> int g() \
                 { static constexpr int s = __builtin_constant_p(f()); return s; }";
    let still = format!(
        "constexpr int f();
{check}
int r = g<int>();
constexpr int f() {{ return 5; }}
int main() {{ return r * 10 + g<int>(); }}
"
    );
    let dep = "#ifndef SECOND
int f();
namespace acme { constexpr int f(); }
#else
namespace acme { constexpr int f() { return 5; } }
#endif
";
    let moved = format!(
        "namespace legacy {{
{check}
}}
int r = legacy::g<int>();
#define SECOND
{INCLUDE}int main() {{ return r * 10 + legacy::g<int>(); }}
"
    );
    let still = program("two_values", String::new(), still, [0, 0]).said(VERIFIED);
    let moved = program("two_values_moved", dep.to_owned(), moved, [0, 0])
        .said("changed 1, derived_changed 1");
    [Program { clang: [11, 11], ..still }, Program { clang: [0, 11], ..moved }]
}

/// Right images that verify refuses, a stated limit: no compiler finds a
/// function of `acme` that changes anything. All compilers 7 and 7.
pub fn right_images() -> Vec<Program> {
    let acme = |name, text: &str| {
        let text = text.replace("ACME", "namespace acme {");
        asked(name, &format!("{text}\n"), SUM, [7, 7]).said(CALL)
    };
    let late = |name, first, second| Late { name, first, second, ..LATE }.program([7, 7]);
    let using = "namespace more { int hit(Any); }\nnamespace acme { using namespace more; }";
    let friend = "namespace acme { struct H { friend int hit(Any) { return 1; } }; }";
    let member = "miss(T()) + hit(typename T::Q())";
    let base = ["", "namespace acme { namespace in { } }\n"];
    let mut programs = vec![
        acme("empty", "ACME }"),
        acme("types", "ACME struct Q { }; enum class C { a }; using I = int; }"),
        acme("extern_c_types", "ACME extern \"C\" { struct Q { int a; }; typedef int I; } }"),
        acme("nested_namespace", "ACME namespace detail { int hit(const K<int> &); } }"),
        acme("using_declaration_of_a_type", "struct Q0 { };\nACME using ::Q0; }"),
        acme(
            "using_directive",
            "namespace more { int hit(const K<int> &); }\nACME using namespace more; }",
        ),
        acme("hidden_friend", "ACME struct H { friend int hit(const K<int> &) { return 1; } }; }"),
        acme("other_function", "ACME int other(int); }"),
        acme("member_function", "ACME struct Y { int get(); }; }"),
        acme("member_template", "ACME struct Y { template <class U> int get(U); }; }"),
        acme("constructor_template", "ACME struct Y { template <class U> Y(const U &); }; }"),
        acme(
            "member_template_of_a_class_template",
            "ACME template <class W> struct Y { template <class U> int get(U); }; }",
        ),
        acme("generic_lambda", "ACME inline auto y = [](auto u) { return u; }; }"),
        acme(
            "deduction_guide",
            "ACME template <class U> struct Y { Y(U, int); }; template <class U> Y(U) -> Y<U>; }",
        ),
        asked("selected", EMPTY, "(sink(T()), typename Box<T>::nope())", [7, 7]),
        asked("argument", EMPTY, "sink(miss(T()), hit(T()))", [7, 7]).said(CALL),
        inner("another_namespace", base[1], member, [7, 7]).said(CALL),
        completed("completed_base", base, INNER_BASE, [7, 7]),
        acme("source_other_function", "namespace legacy { int other(int); }\nACME }"),
        late("source_late", EMPTY, "namespace legacy { }"),
        late("late_hidden_friend", "", friend),
        late("late_empty", "", "namespace acme { }"),
        late("late_nested", "", "namespace acme { namespace v3 { int hit(Any); } }"),
        late("late_directive", "", using),
    ];
    // Nothing else is in the unit, and `acme` holds candidates that do not fit.
    let plain = "constexpr int value = X<legacy::E>::v;\nint main() { return value; }\n";
    let candidate = "namespace acme { struct Q { }; int hit(Q); bool operator==(Q, Q); }\n";
    let both = "namespace legacy { }\nnamespace acme { }\n";
    for (name, expression) in [("call", "hit(T())"), ("compared", "T() == T()")] {
        for (with, acme) in [("empty", EMPTY), ("both", both), ("candidate", candidate)] {
            let name = format!("{name}_{with}");
            let dep = format!("{acme}{}", partial(expression));
            programs.push(program(&name, dep, format!("{CLASS}{plain}"), [7, 7]));
        }
    }
    let concept = "template <class T> concept C = requires (T t) { t == t; };\n";
    let value = "constexpr int value = C<legacy::E> ? 9 : 7;\nint main() { return value; }\n";
    let concept =
        program("concept", format!("{EMPTY}{concept}"), format!("{CLASS}{value}"), [7, 7]);
    programs.push(concept.said(UNRESOLVED));
    programs
}
