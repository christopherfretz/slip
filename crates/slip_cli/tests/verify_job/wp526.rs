//! Exercise the two parses, the marked ranges and the stored result of a
//! verify job. The only claim covers the reference to `legacy::v`. A second
//! edit to unclaimed text may change the literal but cannot share that proof.
use super::*;
use slip_model::keys::Key;
use slip_model::overlay::{Content, Obligation, Overlay, OverlayFile, OverlaySpan};
use slip_verify::run::{DEFERRED_STRINGS, UNWITNESSED_STRINGS};

const REP: &str = "int rep(const char *, int v) { return v; }";
const ONE: &str = "#define ONE(x) rep(#x, x)";
const EXPR: &str = "ONE(pick<T>(legacy::v))";
const INSTANTIATE: &str = "int use() { return check<int>(); }";

/// Every verdict below is one at C++20 and at C++23. The fixture compiles as
/// C++20, and the last `-std` of a command wins.
const CXX23: &str = "-std=c++23";

// Each entry in changes identifies exactly one edited run on both sides.
// Optional foreign bytes occur outside the claimed range.
fn verify_case(name: &str, source: &str, flags: &[&str]) -> Shard {
    let shard = judge(name, source, flags);
    assert_eq!(shard.outcome.status, Status::Ok, "{source}\n{:?}", shard.outcome);
    assert_eq!(
        shard.spellings.as_ref().unwrap().held,
        [slip_model::spellings::Span { first: 0, count: 1 }],
        "{source}"
    );
    shard
}

/// The shard of the edited `source`, read back from its bytes.
fn judge(name: &str, source: &str, flags: &[&str]) -> Shard {
    let pre = format!(
        "namespace legacy {{ int v; }}\ntemplate<class T> T pick(int n) {{ return T(n); }}\n{source}\n"
    );
    let tree = Tree::new(name, &[("a.cpp", &pre)]);
    let observer = tree.observer_of("a.cpp", flags);
    let mapped = tree.map(&observer);
    assert_eq!(mapped.outcome.status, Status::Ok, "{pre}\n{:?}", mapped.outcome);
    let root =
        Key { parent: Parent::Root, kind: KeyKind::Namespace, name: ident("legacy"), disc: None };
    let value = Key {
        parent: Parent::Unit(root.id()),
        kind: KeyKind::Variable,
        name: ident("v"),
        disc: None,
    };
    let mut changes = vec![("namespace legacy", "namespace acme"), ("legacy::v", "acme::v")];
    if pre.contains("return LEFT(") {
        changes.push(("return LEFT(", "return RIGHT("));
    } else if pre.contains("BEFORE") {
        changes.push(("BEFORE", "AFTER"));
    }
    let post = changes.iter().fold(pre.clone(), |text, &(a, b)| text.replace(a, b));
    let mut spans = Vec::new();
    for (a, b) in changes {
        assert_eq!(pre.matches(a).count(), 1, "{pre}");
        assert_eq!(post.matches(b).count(), 1, "{post}");
        let pre_lo = pre.find(a).unwrap() as u64;
        let post_lo = post.find(b).unwrap() as u64;
        spans.push(OverlaySpan {
            pre_lo,
            pre_hi: pre_lo + a.len() as u64,
            post_lo,
            post_hi: post_lo + b.len() as u64,
        });
    }
    let claim = Obligation { file: 0, lo: spans[1].post_lo, hi: spans[1].post_hi, key: value.id() };
    spans.sort_by_key(|s| s.pre_lo);
    let content = |s: &str| Content {
        size: s.len() as u64,
        content: slip_model::hash::content_digest(s.as_bytes()),
    };
    let overlay = Overlay {
        edits: Digest([1; 32]),
        files: vec![OverlayFile {
            path: bytes(&tree.subject.join("a.cpp")),
            pre: content(&pre),
            post: content(&post),
            spans,
        }],
        spellings: vec![claim],
        heads: vec![],
        spelling_roles: vec![],
        residue: vec![],
    };
    overlay.validate().unwrap();
    tree.store.publish_blob(post.as_bytes()).unwrap();
    let id =
        tree.store.publish_object(slip_exec::store::Object::Overlay, &overlay.to_bytes()).unwrap();
    let mut params = tree.params(declared_of(&tree, rename_ns("acme", "legacy"), &[]));
    params.image = Image::overlay(id, overlay.into());
    let shard = tree.verify_with(&observer, &params).unwrap();
    Shard::from_bytes(&shard.to_bytes()).unwrap()
}

fn function(prelude: &str, body: &str, uses: &str) -> String {
    format!("{prelude}\ntemplate<class T> int check() {{ {body} }}\n{uses}")
}

/// The recorded witnesses of the changed strings that a pattern defers.
fn deferred_rows(v: &Shard) -> Vec<u64> {
    let sites = v.relaxed.iter().flatten().flat_map(|a| &a.changed);
    sites.filter(|c| c.is_string()).map(|c| c.rows).collect()
}

fn verified(name: &str, source: &str) {
    verified_by(name, source, &["-fclang-compat=19"]);
    verified_by(&format!("{name}-23"), source, &["-fclang-compat=19", CXX23]);
}

fn verified_by(name: &str, source: &str, flags: &[&str]) {
    let v = verify_case(name, source, flags);
    assert_eq!(kind(&v), VerdictKind::Verified, "{source}\n{:?}", v.verdict);
    assert_eq!(counter(&v, DEFERRED_STRINGS), Some(1));
    assert_eq!(counter(&v, UNWITNESSED_STRINGS), None);
    assert_eq!(deferred_rows(&v), [1]);
    let notes: Vec<_> = v.relaxed.iter().flatten().filter(|n| n.strings > 0).collect();
    assert_eq!(notes.len(), 2, "{notes:?}");
    assert!(notes.iter().all(|n| n.strings == 1), "{notes:?}");
}

/// The pattern alone: no unit instantiates it, and the report says so.
fn verified_unused(name: &str, source: &str) {
    unused_by(name, source, &["-fclang-compat=19"]);
    unused_by(&format!("{name}-23"), source, &["-fclang-compat=19", CXX23]);
}

fn unused_by(name: &str, source: &str, flags: &[&str]) {
    let v = verify_case(name, source, flags);
    assert_eq!(kind(&v), VerdictKind::Verified, "{source}\n{:?}", v.verdict);
    assert_eq!(counter(&v, DEFERRED_STRINGS), Some(1));
    assert_eq!(counter(&v, UNWITNESSED_STRINGS), Some(1));
    assert_eq!(deferred_rows(&v), [0]);
    assert_eq!(v.relaxed.iter().flatten().filter(|n| n.strings > 0).count(), 1);
}

fn refused(name: &str, source: &str) {
    refused_by(name, source, &["-fclang-compat=19"]);
    refused_by(name, source, &["-fclang-compat=22"]);
    refused_by(&format!("{name}-23"), source, &["-fclang-compat=22", CXX23]);
}

fn refused_by(name: &str, source: &str, flags: &[&str]) {
    let v = verify_case(name, source, flags);
    assert_eq!(kind(&v), VerdictKind::Mismatch, "{name}\n{source}\n{:?}", v.verdict);
    let findings = &v.verdict.as_ref().unwrap().findings;
    assert!(
        findings
            .iter()
            .any(|f| matches!(f.kind, FindingKind::Changed | FindingKind::DerivedChanged)),
        "{name}\n{findings:?}"
    );
    assert_eq!(counter(&v, DEFERRED_STRINGS), None, "{name}");
    assert_eq!(counter(&v, UNWITNESSED_STRINGS), None, "{name}");
}

#[test]
fn wp526_member_template_and_forwarded_call() {
    verified(
        "wp526-member",
        &format!(
            "{REP}\n{ONE}\nstruct P {{ template<class T> int run() {{ return {EXPR}; }} }};\nint use() {{ return P().run<int>(); }}"
        ),
    );
    verified(
        "wp526-forward",
        &function(
            &format!("{REP}\n{ONE}\n#define TWO(x) ONE(x)"),
            "return TWO(pick<T>(legacy::v));",
            INSTANTIATE,
        ),
    );
}

#[test]
fn wp526_two_arguments_only_the_marked_one_changes() {
    verified(
        "wp526-two",
        &function(
            "int rep(const char *, const char *, int v) { return v; }\n#define TWO(x,y) rep(#x,#y,x)",
            "return TWO(pick<T>(legacy::v), untouched);",
            INSTANTIATE,
        ),
    );
}

#[test]
fn wp526_deduced_bound_and_mixed_specializations_refuse() {
    let by_bound = "template<unsigned long N> int rep(const char (&)[N], int) { return int(N); }";
    let mixed = "int rep(const char*, int v) { return v; }\ntemplate<unsigned long N> int rep(const char (&)[N], long) { return int(N); }";
    let unknown = "int rep(const char*, int v) { return v; }\ntemplate<class U> int rep(const char*, U v) { return int(v); }";
    for (tag, rep, uses) in [
        ("wp526-bound", by_bound, INSTANTIATE),
        ("wp526-mixed", mixed, "int use() { return check<int>() + check<long>(); }"),
        ("wp526-mixed-reverse", mixed, "int use() { return check<long>() + check<int>(); }"),
        ("wp526-unknown", unknown, "int use() { return check<int>() + check<double>(); }"),
    ] {
        refused(tag, &function(&format!("{rep}\n{ONE}"), &format!("return {EXPR};"), uses));
    }
}

#[test]
fn wp526_other_uses_are_not_deferred_arguments() {
    for (name, definition) in [
        ("sizeof", "rep_size(sizeof(#x),x)"),
        ("auto-ref", "([&] { auto &s = #x; return int(sizeof(s)) + (x); }())"),
        ("array", "([&] { char s[] = #x; return int(sizeof(s)) + (x); }())"),
        ("decltype", "rep_size(sizeof(decltype(#x)),x)"),
        ("template", "constant<sizeof(#x)>() + (x)"),
    ] {
        let prelude = format!(
            "template<unsigned long N> int constant() {{ return int(N); }}\nint rep_size(unsigned long n,int x) {{ return int(n)+x; }}\n#define ONE(x) {definition}"
        );
        refused(
            &format!("wp526-{name}"),
            &function(&prelude, &format!("return {EXPR};"), INSTANTIATE),
        );
        refused(
            &format!("wp526-{name}-unused"),
            &function(&prelude, &format!("return {EXPR};"), ""),
        );
    }
}

#[test]
fn wp526_foreign_piece_stays_strict_in_pattern_and_instantiation() {
    for (name, rep, spelling) in [
        ("manual", REP, "\"BEFORE\""),
        ("concatenated", REP, "\"BEFORE\" #x"),
        ("concatenated-after", REP, "#x \"BEFORE\""),
        ("pasted", "int rep(const char8_t *,int x){return x;}", "PASTE(u8, \"BEFORE\")"),
    ] {
        let prelude = format!("{rep}\n#define PASTE(a,b) a##b\n#define ONE(x) rep({spelling}, x)");
        for uses in ["", INSTANTIATE] {
            refused(
                &format!("wp526-{name}"),
                &function(&prelude, &format!("return {EXPR};"), uses),
            );
        }
    }
}

#[test]
fn wp526_unrelated_edit_cannot_pay_for_the_other_argument() {
    let prelude = format!("{REP}\n#define TWO(x,y) rep(#y,x)");
    for uses in ["", INSTANTIATE] {
        refused(
            "wp526-outside",
            &function(&prelude, "return TWO(pick<T>(legacy::v), BEFORE);", uses),
        );
    }
}

/// An edit without a claim inside the same argument as the claimed one. The
/// expression drops the token, so nothing but the literal shows the edit.
#[test]
fn wp526_unrelated_edit_in_the_same_argument_refuses() {
    let prelude = format!("{REP}\n#define DROP(x)\n{ONE}");
    let call = |token: &str, after: bool| {
        let (arg, drop) = ("pick<T>(legacy::v)", format!("DROP({token})"));
        if after {
            format!("return ONE({arg} {drop});")
        } else {
            format!("return ONE({drop} {arg});")
        }
    };
    for after in [false, true] {
        for uses in ["", INSTANTIATE] {
            refused("wp526-same-argument", &function(&prelude, &call("BEFORE", after), uses));
        }
        let good = function(&prelude, &call("same", after), INSTANTIATE);
        verified("wp526-same-argument-good", &good);
    }
}

/// An argument that is only stringized binds nothing: no reference in the
/// program holds the claim on the edited name, so the literal has no proof.
#[test]
fn wp526_a_name_that_is_only_text_refuses() {
    let prelude = format!("{REP}\n#define TWO(x,y) rep(#x,y)");
    for uses in ["", INSTANTIATE] {
        for flags in [&["-fclang-compat=19"][..], &["-fclang-compat=19", CXX23]] {
            let source = function(&prelude, "return TWO(legacy::v, pick<T>(1));", uses);
            let v = judge("wp526-only-text", &source, flags);
            assert_eq!(v.outcome.status, Status::Ok, "{:?}", v.outcome);
            assert!(v.spellings.as_ref().unwrap().held.is_empty());
            assert_eq!(kind(&v), VerdictKind::Mismatch, "{source}\n{:?}", v.verdict);
            assert_eq!(counter(&v, DEFERRED_STRINGS), None);
        }
    }
}

/// A constant expression can read the characters, and the function that
/// takes them decays the literal like any other.
#[test]
fn wp526_constant_expressions_refuse() {
    let read = "constexpr int rep(const char *text, int n) { return text[0] + n; }";
    let prelude = format!("template<int N> struct Box {{ enum {{ value = N }}; }};\n{read}\n{ONE}");
    for (name, body) in [
        ("static-assert", "static_assert(@ > 0); return 0;"),
        ("if-constexpr", "if constexpr (@ > 0) return 1; return 0;"),
        ("bound", "char a[@]; return sizeof(a);"),
        ("constexpr-variable", "constexpr int n = @; return n;"),
        ("case", "switch (int(T())) { case @: return 1; } return 0;"),
        ("sizeof", "return sizeof(@);"),
        ("decltype", "decltype(@) n = 0; return n;"),
        ("noexcept", "return noexcept(@);"),
        ("template-argument", "return Box<(@)>::value;"),
        ("alignas", "alignas((@) > 0 ? 8 : 16) int n = 0; return n;"),
        ("enumerator", "enum { E = @ }; return E;"),
        ("static-constexpr", "static constexpr int n = @; return n;"),
        ("constant-braces", "constexpr int n{@}; return n;"),
    ] {
        let expr = "ONE(T(0) + int(sizeof(legacy::v)))";
        for uses in ["", INSTANTIATE] {
            refused(&format!("wp526-{name}"), &function(&prelude, &body.replace('@', expr), uses));
        }
    }
}

#[test]
fn wp526_unchanged_argument_and_a_hand_edit_beside_the_macro() {
    let switch = format!("{REP}\n#define LEFT(x,y,z) rep(#y,x)\n#define RIGHT(x,y,z) rep(#z,x)");
    let literal = format!("{REP}\n{ONE}");
    for uses in ["", INSTANTIATE] {
        refused(
            "wp526-other-token",
            &function(&switch, "return LEFT(pick<T>(legacy::v), first, second);", uses),
        );
        refused(
            "wp526-beside",
            &function(&literal, &format!("return rep(\"BEFORE\", {EXPR});"), uses),
        );
    }
}

#[test]
fn wp526_default_argument_requires_and_noexcept_are_not_function_bodies() {
    for (name, declaration) in [
        ("default", "int check(int n = EXPR) { return n; }"),
        ("requires", "int check() requires requires { EXPR; } { return 0; }"),
        ("noexcept", "int check() noexcept(noexcept(EXPR)) { return 0; }"),
    ] {
        let source = format!(
            "{REP}\n{ONE}\ntemplate<class T> {}\n{INSTANTIATE}",
            declaration.replace("EXPR", EXPR)
        );
        refused(&format!("wp526-{name}"), &source);
    }
}

/// A pattern can be a member of a class template or of a partial
/// specialization, and the call can stand in a condition.
#[test]
fn wp526_other_patterns_and_a_condition() {
    let member = format!("int run() {{ return {EXPR}; }}");
    let class = format!("{REP}\n{ONE}\ntemplate<class T> struct P {{ {member} }};\n");
    let partial = format!(
        "{REP}\n{ONE}\ntemplate<class T> struct P;\ntemplate<class T> struct P<T*> {{ {member} }};\n"
    );
    let condition =
        function(&format!("{REP}\n{ONE}"), &format!("if ({EXPR}) return 1; return 0;"), "");
    for (name, source, uses) in [
        ("class", class, "int use() { return P<int>().run(); }"),
        ("partial", partial, "int use() { return P<int*>().run(); }"),
        ("condition", condition, INSTANTIATE),
    ] {
        verified(&format!("wp526-{name}"), &format!("{source}{uses}"));
        verified_unused(&format!("wp526-{name}-unused"), &source);
    }
}

const PACK: &str = "struct Ok { int n; Ok(const char *, int x) : n(x) {} };
struct Bad { int n; template<unsigned long N> Bad(const char (&)[N], int) : n(int(N)) {} };
#define ONE(x) Ts(#x, x).n
template<class... Ts> int all() { return (ONE(legacy::v) + ... + 0); }
";

/// One occurrence in a pack expansion is several uses in one instantiation.
/// The use that decays cannot answer for the one that reads the bound,
/// whichever comes first, and neither can the use of another instantiation.
///
/// The relaxed walk still admits the use that decays: its conversion is in
/// its own stream, and that proof is about this use alone. The use beside it
/// is a literal of the same unit and stays strict, so the unit differs. That
/// is why the refusal is checked on the verdict and not on the number of
/// admitted sites, which is one here.
#[test]
fn wp526_a_pack_with_a_bound_use_refuses() {
    for (name, uses) in [
        ("first", "int use() { return all<Ok, Bad>(); }"),
        ("second", "int use() { return all<Bad, Ok>(); }"),
        ("apart", "int use() { return all<Ok>() + all<Bad>(); }"),
    ] {
        refused(&format!("wp526-pack-{name}"), &format!("{PACK}{uses}"));
    }
}

/// The same with a bound that is written: the image does not compile, so
/// there is nothing to accept.
#[test]
fn wp526_a_pack_with_a_written_bound_refuses() {
    let source = "struct Ok { Ok(const char *); };
struct Bad { const char (&r)[10]; };
#define S(x) #x
template<class... Ts> void all() { ((void)Ts(S(legacy::v)), ...); }
void use() { all<Ok, Bad>(); }
";
    let v = judge("wp526-pack-written", source, &["-fclang-compat=19"]);
    assert_ne!(v.outcome.status, Status::Ok, "{:?}", v.verdict);
    assert!(v.verdict.is_none_or(|v| v.kind != VerdictKind::Verified));
}

fn body(text: &str, uses: &str) -> String {
    function(&format!("{REP}\n{ONE}"), &text.replace('@', EXPR), uses)
}

/// A lost move, not a wrong image: the instantiated call operator decays
/// the literal, but the front end gives no proof for a use inside a lambda.
/// Without an instantiation there is no such use, and the pattern passes.
#[test]
fn wp526_lost_move_lambda_in_an_instantiated_pattern() {
    for (name, text) in [
        ("stored", "auto f = [] { return @; }; return f();"),
        ("in-place", "return [] { return @; }();"),
        ("capture", "int k = 1; auto f = [&] { return k + @; }; return f();"),
        ("generic", "auto f = [](auto n) { return ONE(n + legacy::v); }; return f(T{});"),
    ] {
        refused(&format!("wp526-lambda-{name}"), &body(text, INSTANTIATE));
        verified_unused(&format!("wp526-lambda-{name}-unused"), &body(text, ""));
    }
}

/// Lost moves as well: a loop over a range, a `static` variable, a
/// `constexpr` function and a pack whose uses all decay have no proof in the
/// front end's answer.
#[test]
fn wp526_lost_moves_without_a_proof() {
    refused(
        "wp526-range-for",
        &body("int a[1] = {1}; for (int i : a) return i + @; return 0;", INSTANTIATE),
    );
    refused("wp526-static-local", &body("static int r = @; return r;", INSTANTIATE));
    refused(
        "wp526-constexpr",
        &function(&format!("constexpr {REP}\n{ONE}"), &format!("return {EXPR};"), INSTANTIATE),
    );
    refused("wp526-pack-ok", &format!("{PACK}int use() {{ return all<Ok, Ok>(); }}"));
}

const STATIC_MEMBER: &str = "struct Res { int n; Res(int x) : n(x) {} explicit operator bool() const { return n != 0; } };
struct Eq { template<class A> static Res Compare(const char *, const A &a) { return Res(int(a)); } };
#define ONE(x) Eq::Compare(#x, x)";

/// An initializer, a condition variable, a `switch`, and a call of a static
/// member function, which is what the assertions of a test library expand to.
#[test]
fn wp526_initializers_and_static_members() {
    let judged = verified;
    for (name, text) in [
        ("local", "int r = @; return r;"),
        ("if-variable", "if (int r = @) return r; return 0;"),
        ("while-variable", "while (int r = @) return r; return 0;"),
        ("switch", "switch (@) { default: return 0; }"),
    ] {
        judged(&format!("wp526-{name}"), &body(text, INSTANTIATE));
    }
    for (name, text) in [
        ("member", "return @.n;"),
        ("member-variable", "if (const Res r = @) return 1; else return 0;"),
    ] {
        let source = function(STATIC_MEMBER, &text.replace('@', EXPR), INSTANTIATE);
        judged(&format!("wp526-static-{name}"), &source);
    }
}

/// The wrong twins of the test above, whatever the front end proves: the
/// overload that the second instantiation selects reads the bound.
#[test]
fn wp526_initializers_and_static_members_with_a_bound_refuse() {
    let uses = "int use() { return check<int>() + check<long>(); }";
    let mixed = "template<unsigned long N> int rep(const char (&)[N], long) { return int(N); }";
    let free = format!("{REP}\n{mixed}\n{ONE}");
    let member = format!(
        "struct Eq {{ static {REP}\n{} }};\n#define ONE(x) Eq::rep(#x, x)",
        mixed.replace(" int rep", " static int rep")
    );
    for (name, prelude) in [("free", free), ("member", member)] {
        for (form, text) in [
            ("return", "return @;"),
            ("local", "int r = @; return r;"),
            ("if-variable", "if (int r = @) return r; return 0;"),
            ("switch", "switch (@) { default: return 0; }"),
        ] {
            refused(
                &format!("wp526-{name}-{form}"),
                &function(&prelude, &text.replace('@', EXPR), uses),
            );
        }
    }
}

/// A call of a function object of a class with one `operator()`, plain or a
/// template, has a proof in every form that a function's call has.
#[test]
fn wp526_function_objects() {
    for (name, operator) in [
        ("plain", "int operator()(const char *, int v) const { return v; }"),
        (
            "template",
            "template<class A> int operator()(const char *, A v) const { return int(v); }",
        ),
    ] {
        let prelude = format!("struct F {{ {operator} }};\n#define ONE(x) F{{}}(#x, x)");
        for (form, text) in CALL_FORMS {
            let source = function(&prelude, &text.replace('@', EXPR), INSTANTIATE);
            verified(&format!("wp526-object-{name}-{form}"), &source);
        }
    }
}

const CALL_FORMS: [(&str, &str); 5] = [
    ("return", "return @;"),
    ("local", "int r = @; return r;"),
    ("const-local", "const int r = @; return r;"),
    ("if-variable", "if (int r = @) return r; return 0;"),
    ("for-variable", "for (int r = @; r > 0;) return r; return 0;"),
];

/// The wrong twins, for function objects and for static member functions: an
/// instantiation reads the bound, whether the overload is in the class or
/// comes from a base, or the callee can be evaluated by a compiler. Two more
/// have no proof, though no image of them changes: an explicit specialization
/// and one that a friend declaration names.
#[test]
fn wp526_function_objects_and_static_members_refuse() {
    let object = "#define ONE(x) F{}(#x, x)";
    let member = "#define ONE(x) Q::rep(#x, x)";
    let bound = "(const char (&)[N], long)";
    let uses = "int use() { return check<int>() + check<long>(); }";
    for (name, class, one) in [
        (
            "object-bound",
            "struct F { template<unsigned long N> int operator()(const char (&)[N], int) const { return int(N); } };".to_owned(),
            object,
        ),
        (
            "object-mixed",
            format!("struct F {{ int operator()(const char *, int v) const {{ return v; }} template<unsigned long N> int operator(){bound} const {{ return int(N); }} }};"),
            object,
        ),
        (
            "object-base",
            format!("struct B {{ template<unsigned long N> int operator(){bound} const {{ return int(N); }} }};\nstruct F : B {{ using B::operator(); int operator()(const char *, int v) const {{ return v; }} }};"),
            object,
        ),
        (
            "object-constexpr",
            "struct F { constexpr int operator()(const char *t, int v) const { return t[8] + v; } };".to_owned(),
            object,
        ),
        (
            "object-template-constexpr",
            "struct F { template<class A> constexpr int operator()(const char *t, A v) const { return t[8] + int(v); } };".to_owned(),
            object,
        ),
        (
            "object-friend",
            "struct F { template<class A> int operator()(const char *, A v) const { return int(v); } };\nstruct W { friend int F::operator()<int>(const char *, int) const; };".to_owned(),
            object,
        ),
        (
            "static-base",
            format!("struct B {{ template<unsigned long N> static int rep{bound} {{ return int(N); }} }};\nstruct Q : B {{ using B::rep; static {REP} }};"),
            member,
        ),
        (
            "static-constexpr",
            "struct Q { static constexpr int rep(const char *t, int v) { return t[8] + v; } };".to_owned(),
            member,
        ),
        (
            "static-specialized",
            "struct Q { template<class A> static int rep(const char *, A v) { return int(v); } };\ntemplate<> int Q::rep<long>(const char *t, long) { return int(sizeof(t)); }".to_owned(),
            member,
        ),
    ] {
        for (form, text) in CALL_FORMS {
            let source = function(&format!("{class}\n{one}"), &text.replace('@', EXPR), uses);
            refused(&format!("wp526-{name}-{form}"), &source);
        }
    }
}

/// One newer spelling of a pattern: its name, whether it needs C++23, the
/// text around the literal's function, and the uses that instantiate it with
/// `int` alone and with `long` too.
type Newer = (&'static str, bool, &'static str, &'static str, &'static str);

const NEWER: &[Newer] = &[
    (
        "abbreviated",
        false,
        "int check(auto t) { using T = decltype(t); return @; }",
        "int use() { return check(1); }",
        "int use() { return check(1) + check(1L); }",
    ),
    (
        "constrained",
        false,
        "template<class T> concept Small = sizeof(T) <= 8;\ntemplate<Small T> int check() { return @; }",
        "int use() { return check<int>(); }",
        "int use() { return check<int>() + check<long>(); }",
    ),
    (
        "trailing-requires",
        false,
        "template<class T> struct P { int run() requires (sizeof(T) <= 8) { return @; } };",
        "int use() { return P<int>().run(); }",
        "int use() { return P<int>().run() + P<long>().run(); }",
    ),
    (
        "explicit-object",
        true,
        "template<class U> struct P { using V = U; int run(this auto self) { using T = typename decltype(self)::V; return @; } };",
        "int use() { return P<int>().run(); }",
        "int use() { return P<int>().run() + P<long>().run(); }",
    ),
    (
        "static-call",
        true,
        "template<class T> struct P { static int operator()() { return @; } };",
        "int use() { return P<int>()(); }",
        "int use() { return P<int>()() + P<long>()(); }",
    ),
    (
        "subscript",
        true,
        "template<class T> struct P { int operator[](int, int) { return @; } };",
        "int use() { return P<int>()[1, 2]; }",
        "int use() { return P<int>()[1, 2] + P<long>()[1, 2]; }",
    ),
];

/// Every form of C++20 at both standards, those of C++23 at C++23, with the
/// twin whose second instantiation reads the bound.
#[test]
fn wp526_newer_patterns() {
    let mixed = "template<unsigned long N> int rep(const char (&)[N], long) { return int(N); }";
    for &(name, only23, pattern, int, both) in NEWER {
        let pattern = pattern.replace('@', EXPR);
        let good = format!("{REP}\n{ONE}\n{pattern}\n");
        let wrong = format!("{REP}\n{mixed}\n{ONE}\n{pattern}\n{both}");
        let name = format!("wp526-newer-{name}");
        if only23 {
            let flags = &["-fclang-compat=19", CXX23];
            verified_by(&name, &format!("{good}{int}"), flags);
            unused_by(&format!("{name}-unused"), &good, flags);
            refused_by(&format!("{name}-wrong"), &wrong, flags);
        } else {
            verified(&name, &format!("{good}{int}"));
            verified_unused(&format!("{name}-unused"), &good);
            refused(&format!("{name}-wrong"), &wrong);
        }
    }
}

/// A use that a compiler evaluates can read the characters: `consteval`
/// functions (C++20), and either branch of `if consteval` (C++23), which
/// stands in a `constexpr` function.
#[test]
fn wp526_consteval_refuses() {
    let read = "constexpr int rep(const char *text, int n) { return text[0] + n; }";
    let expr = "ONE(T(0) + int(sizeof(legacy::v)))";
    let source = |declaration: &str, uses: &str| {
        format!("{read}\n{ONE}\n{}\n{uses}", declaration.replace('@', expr))
    };
    let known = "static_assert(check<int>() > 0);\nint use() { return check<int>(); }";
    for uses in ["", known] {
        refused(
            "wp526-consteval",
            &source("template<class T> consteval int check() { return @; }", uses),
        );
        for (name, body) in [
            ("then", "if consteval { return @; } return 1;"),
            ("else", "if consteval { return 1; } else { return @; }"),
            ("not", "if !consteval { return @; } return 1;"),
        ] {
            let text = format!("template<class T> constexpr int check() {{ {body} }}");
            let flags = &["-fclang-compat=22", CXX23];
            refused_by(&format!("wp526-if-consteval-{name}"), &source(&text, uses), flags);
        }
    }
}
