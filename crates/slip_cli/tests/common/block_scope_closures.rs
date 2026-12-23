//! Programs that return 7 and whose `using namespace sys;` stands in a
//! closure where a change of the directive has no finding of its own
//! (`spec/verify.md` §8, WP-602). `llvm::sys` moves to `llvm::msys`, and
//! `llvm::w` holds another `msys`. The migration tests and the tests of hand
//! images share them.

#![allow(dead_code, reason = "each test file uses a part")]

pub struct Program {
    pub tag: String,
    pub text: String,
    /// What the program returns when the directive names `llvm::w::msys`.
    pub wrong: i32,
    /// Whether the wrong image alone has `derived_changed` of the
    /// namespace's operand unit.
    pub operands: bool,
    pub standards: &'static [&'static str],
}

/// The standards that have a lambda in an unevaluated operand.
const UNEVALUATED: &[&str] = &["c++20", "c++23"];

impl Program {
    /// The program, with the directive as `named`.
    pub fn directive(&self, named: &str) -> String {
        let text = self.text.replace("using namespace sys;", &format!("using namespace {named};"));
        assert_ne!(text, self.text, "{}", self.tag);
        text
    }
}

/// `f` moves from `llvm::sys`; `llvm::w` holds another `msys::f`.
pub fn beside_another(function: &str, call: &str) -> String {
    format!(
        "namespace llvm {{\nnamespace sys {{ inline int f() {{ return 7; }} }}\nnamespace w {{\n\
         namespace msys {{ inline int f() {{ return 9; }} }}\n{function}\n}}\n}}\n\
         int main() {{ return {call}; }}\n"
    )
}

/// `#` in `declared` and `call` is the closure's type; `g` has the body `call`.
fn called(tag: &str, declared: &str, call: &str, operands: bool) -> Program {
    const CLOSURE: &str =
        "decltype([] { using namespace fb; using namespace sys; return E{} == E{} ? 7 : 50; })";
    let text = format!(
        "struct E {{ int v; }};\nnamespace fb {{ template<class T> \
         constexpr bool operator==(const T&, const T&) {{ return false; }} }}\n\
         namespace llvm {{\nnamespace sys {{ constexpr bool operator==(E, E) {{ return true; }} }}\n\
         namespace w {{\nnamespace msys {{ constexpr bool operator==(E, E) {{ return false; }} }}\n\
         {declared}\ninline int g() {{ {call} }}\n}}\n}}\nint main() {{ return llvm::w::g(); }}\n"
    )
    .replace('#', CLOSURE);
    Program { tag: format!("closure-{tag}"), text, wrong: 50, operands, standards: UNEVALUATED }
}

/// The closure is called through the type of a function's parameter. The
/// ordinary mode moves no such function.
pub fn of_a_parameter() -> Program {
    let declared = "inline int h(void (*)(#*)) { return 1; }\ntemplate<class> struct W; \
                    template<class F> struct W<int (*)(void (*)(F*))> { int m() { return F{}(); } };";
    called("parameter-function-pointer", declared, "return W<decltype(&h)>{}.m();", true)
}

/// The closure is called through another type at namespace scope, or through
/// the base or a member of a local class.
pub fn of_a_type() -> Vec<Program> {
    const CALL: &str = "template<class F> int call(void (*)(F*)) { return F{}(); }";
    [
        ("local-base", String::new(), "struct L : # { }; return L{}();", false),
        (
            "local-base-argument",
            "template<class F> struct W { int m() { return F{}(); } };".to_owned(),
            "struct L : W<#> { }; return L{}.m();",
            false,
        ),
        (
            "local-field-pointer",
            CALL.to_owned(),
            "struct L { void (*p)(#*); }; return call(L{}.p);",
            false,
        ),
        (
            "alias-function-pointer",
            format!("using P = void (*)(#*); {CALL}"),
            "return call(P{});",
            true,
        ),
        (
            "alias-member-pointer",
            "struct S; using P = int (S::*)(#*);\n\
             template<class F> int call(int (S::*)(F*)) { return F{}(); }"
                .to_owned(),
            "return call(P{});",
            true,
        ),
        (
            "variable-function-pointer",
            format!("inline void (*p)(#*) = nullptr; {CALL}"),
            "return call(p);",
            true,
        ),
        (
            "argument-function-type",
            "template<class> struct W; \
             template<class F> struct W<int(F)> { int m() { return F{}(); } };\n\
             using A = W<int(#)>;"
                .to_owned(),
            "return A{}.m();",
            true,
        ),
        (
            "return-function-pointer",
            format!("{CALL}\ninline auto o() -> void (*)(#*) {{ return nullptr; }}"),
            "return call(o());",
            true,
        ),
    ]
    .into_iter()
    .map(|(tag, declared, call, operands)| called(tag, &declared, call, operands))
    .collect()
}

/// A type or a constant at namespace scope measures the closure. No value
/// depends on the directive.
pub fn measured() -> Vec<Program> {
    [
        ("static-assert", "static_assert(sizeof(#) == 1);"),
        ("alignas", "struct alignas(sizeof(#) * 8) S { };"),
        ("enumerator", "enum class Q { q = sizeof(#) };"),
        ("enum-base", "enum Q : decltype(#{}()) { q };"),
        ("specialization", "template<class T> struct W { }; template<> struct W<#> { };"),
        ("instantiation", "template<class T> struct W { }; template struct W<#>;"),
        (
            "partial",
            "template<class T, int> struct W { }; template<class T> struct W<T, sizeof(#)> { };",
        ),
    ]
    .into_iter()
    .map(|(tag, declaration)| {
        let closure = "decltype([] { using namespace sys; return 7; })";
        Program {
            tag: format!("measured-{tag}"),
            text: beside_another(&declaration.replace('#', closure), "7"),
            wrong: 7,
            operands: false,
            standards: UNEVALUATED,
        }
    })
    .collect()
}

/// Two assertions of one namespace, `first` and another. The first two pairs
/// differ at most inside their lambdas and have one key; the last does not.
pub fn assertions() -> [Program; 3] {
    let assertion = |value: &str, not: &str| {
        format!("static_assert({not}[] {{ using namespace sys; return {value}; }}());\n")
    };
    let first = assertion("true", "");
    [
        ("equal", first.clone()),
        ("other-lambda", assertion("1 == 1", "")),
        ("other-text", assertion("true", "!!")),
    ]
    .map(|(tag, second)| Program {
        tag: format!("assertions-{tag}"),
        text: beside_another(&format!("{first}{second}"), "7"),
        wrong: 7,
        operands: false,
        standards: &["c++17", "c++20", "c++23"],
    })
}
