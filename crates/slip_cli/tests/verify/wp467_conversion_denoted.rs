//! WP-467: a conversion-function name is compared by the type it denotes
//! (`spec/digest.md` §2.5 "Conversion-function names"), under the run's
//! declared rules, in a declaration, a definition and a use alike. The
//! written qualifier of the conversion operand is not part of the key; a
//! real change of the denoted type stays a finding.

use super::{Fixture, Value, assert_verdict, declare, groups, image, oracle, run_bounded, states};

/// `dep.h`: read-only, it stays in `legacy` under the run's rules.
const DEP: &str = "#pragma once
namespace legacy {
template <typename T> class ArrayRef {
public:
  ArrayRef() {}
  template <typename U> ArrayRef(const ArrayRef<U> &) {}
  int size() const { return 1; }
};
struct Alloc1 {};
struct Alloc2 {};
template <typename T, typename A = Alloc1> class Vec {
public:
  int size() const { return 3; }
};
template <class...> using void_t = void;
}
namespace other {
template <typename T> class ArrayRef {
public:
  int size() const { return 2; }
};
}
";

/// Both trees build with the oracle; `relocate legacy => :: acme` is
/// declared with `dep.h` read-only, and the post tree is verified.
fn verify_moved(name: &str, pre: &str, post: &str) -> (super::Out, Value) {
    let fixture = Fixture::new(name);
    fixture.both("dep.h", DEP);
    fixture.write("s/main.cpp", pre);
    fixture.write("post/main.cpp", post);
    fixture.db(&["main.cpp"]);
    for dir in ["s", "post"] {
        let mut clang = oracle::oracle().compile();
        clang.current_dir(fixture.path(dir)).args(["-std=c++17", "-fsyntax-only", "main.cpp"]);
        let built = run_bounded(clang);
        assert_eq!(built.code(), Some(0), "{dir}: {built:?}");
    }
    let plan = fixture.parse();
    fixture.write("relocation.txt", "relocate legacy => :: acme\n");
    let mut paths = Vec::new();
    let mut args = image(&fixture, &mut paths);
    let mut declaration = args.clone();
    declaration.extend(["--owned", "s", "--readonly", "s/dep.h"]);
    let declared = declare(&fixture, &plan, "relocation.txt", &declaration);
    assert_eq!(declared.code(), Some(0), "{declared:?}");
    args.extend(["--declared", "d.decl", "--locate", "16"]);
    fixture.verify_report(&plan, &args)
}

fn assert_verified(out: &super::Out, report: &Value) {
    assert_verdict(out, report, "verified");
    assert_eq!(states(report), [1, 0, 0, 0, 0, 0, 0]);
    assert!(groups(report).is_empty(), "{out:?}");
}

/// Refuted, with a `changed` group whose name is `holder`.
fn assert_refuted(out: &super::Out, report: &Value, holder: &str) {
    assert_verdict(out, report, "not_verified");
    assert_eq!(states(report), [0, 0, 1, 0, 0, 0, 0], "{out:?}");
    let groups = groups(report);
    assert!(
        groups.iter().any(|(kind, name)| kind == "changed" && name == holder),
        "{groups:?}\n{out:?}"
    );
}

/// The `TinyPtrVector` shape: a class template whose conversion function
/// template calls the plain conversion by its conversion-function-id.
fn tiny(ns: &str, arr: &str) -> String {
    format!(
        r#"#include "dep.h"
namespace {ns} {{
template <typename EltTy> class TinyPtrVector {{
public:
  operator {arr}<EltTy>() const {{ return {arr}<EltTy>(); }}
  template <typename U> operator {arr}<U>() const {{ return operator {arr}<EltTy>(); }}
}};
}}
int main() {{
  {ns}::TinyPtrVector<int *> v;
  legacy::ArrayRef<int *const> r = v;
  legacy::ArrayRef<int *> s = v;
  return r.size() + s.size() != 2;
}}
"#
    )
}

// The -277 closure shape: the class moves, the converted-to type stays in
// the old root, so every `ArrayRef` is respelled `legacy::ArrayRef`.
#[test]
fn wp467_tiny_ptr_vector_respelled_with_a_qualifier_verifies() {
    let (out, report) = verify_moved(
        "wp467-tiny-stay",
        &tiny("legacy", "ArrayRef"),
        &tiny("acme", "legacy::ArrayRef"),
    );
    assert_verified(&out, &report);
}

/// [`tiny`] with its own `Ref` template, owned, so it moves too: the
/// class qualifies it `{q}Ref` in its own namespace.
fn tiny_own(ns: &str, q: &str) -> String {
    format!(
        r#"#include "dep.h"
namespace {ns} {{
template <typename T> class Ref {{
public:
  Ref() {{}}
  template <typename U> Ref(const Ref<U> &) {{}}
  int size() const {{ return 1; }}
}};
template <typename EltTy> class TinyPtrVector {{
public:
  operator {q}Ref<EltTy>() const {{ return {q}Ref<EltTy>(); }}
  template <typename U> operator {q}Ref<U>() const {{ return operator {q}Ref<EltTy>(); }}
}};
}}
int main() {{
  {ns}::TinyPtrVector<int *> v;
  {ns}::Ref<int *const> r = v;
  {ns}::Ref<int *> s = v;
  return r.size() + s.size() != 2;
}}
"#
    )
}

// The converted-to template moves with the class: `legacy::Ref` becomes
// `acme::Ref`, and an unqualified `Ref` becomes `::acme::Ref`.
#[test]
fn wp467_tiny_ptr_vector_respelled_to_the_new_root_verifies() {
    let (out, report) = verify_moved(
        "wp467-tiny-moved",
        &tiny_own("legacy", "legacy::"),
        &tiny_own("acme", "acme::"),
    );
    assert_verified(&out, &report);
    let (out, report) = verify_moved(
        "wp467-tiny-moved-root",
        &tiny_own("legacy", ""),
        &tiny_own("acme", "::acme::"),
    );
    assert_verified(&out, &report);
}

/// A non-template class, an out-of-line definition, uses by an explicit
/// conversion-function-id (dependent and not), a using-declaration, a
/// friend, an explicit instantiation and an explicit specialisation, all
/// naming `{q}ArrayRef`.
fn kinds(ns: &str, q: &str) -> String {
    format!(
        r#"#include "dep.h"
namespace {ns} {{
struct Holder {{
  operator {q}ArrayRef<int>() const {{ return {q}ArrayRef<int>(); }}
}};
template <typename T> class C {{
public:
  operator {q}ArrayRef<T>() const;
  int get() const {{ return this->operator {q}ArrayRef<T>().size(); }}
}};
template <typename T> C<T>::operator {q}ArrayRef<T>() const {{ return {q}ArrayRef<T>(); }}
template <typename T> int use(const C<T> &t) {{
  return t.operator {q}ArrayRef<int>().size() + t.operator {q}ArrayRef<T>().size();
}}
template <typename T> class D : public C<T> {{
public:
  using C<T>::operator {q}ArrayRef<T>;
}};
struct Conv {{
  operator {q}ArrayRef<long>() const;
}};
class Peer {{
  friend Conv::operator {q}ArrayRef<long>() const;
  static int secret() {{ return 1; }}
}};
Conv::operator {q}ArrayRef<long>() const {{
  return Peer::secret() ? {q}ArrayRef<long>() : {q}ArrayRef<long>();
}}
template <typename E> class Tiny {{
public:
  template <typename U> operator {q}ArrayRef<U>() const {{ return {q}ArrayRef<U>(); }}
}};
template Tiny<int>::operator {q}ArrayRef<int *>() const;
template <> template <> Tiny<char>::operator {q}ArrayRef<char>() const {{ return {q}ArrayRef<char>(); }}
template class C<long>;
}}
int main() {{
  {ns}::Holder h;
  {ns}::C<int> c;
  {ns}::D<int> d;
  legacy::ArrayRef<int> r = h;
  legacy::ArrayRef<long> l = {ns}::Conv();
  legacy::ArrayRef<char> ch = {ns}::Tiny<char>();
  return r.size() + c.get() + d.get() + {ns}::use(c) + l.size() + ch.size() != 7;
}}
"#
    )
}

// Each place a conversion-function name is written compares by the type
// it denotes: the declaration, the definition, a use, a using-declaration,
// a friend, an explicit instantiation and an explicit specialisation.
#[test]
fn wp467_every_kind_of_conversion_name_respelled_with_a_qualifier_verifies() {
    let (out, report) =
        verify_moved("wp467-kinds", &kinds("legacy", ""), &kinds("acme", "legacy::"));
    assert_verified(&out, &report);
}

// An explicit instantiation or explicit specialisation naming another
// conversion is a finding: its name is the canonical `DeclName`, as a
// declaration's.
#[test]
fn wp467_explicit_instantiation_or_specialisation_of_another_conversion_is_refuted() {
    let post = kinds("acme", "legacy::");
    for (name, from, to) in [
        (
            "wp467-kinds-instantiation",
            "template Tiny<int>::operator legacy::ArrayRef<int *>() const;",
            "template Tiny<int>::operator legacy::ArrayRef<long *>() const;",
        ),
        (
            "wp467-kinds-specialisation",
            "Tiny<char>::operator legacy::ArrayRef<char>() const { return legacy::ArrayRef<char>(); }",
            "Tiny<char>::operator legacy::ArrayRef<signed char>() const { return {}; }",
        ),
    ] {
        assert!(post.contains(from), "{name}");
        let (out, report) = verify_moved(name, &kinds("legacy", ""), &post.replace(from, to));
        assert_verdict(&out, &report, "not_verified");
        assert_eq!(states(&report), [0, 0, 1, 0, 0, 0, 0], "{out:?}");
    }
}

/// A class template whose `pick()` names one of its conversion functions
/// by `{target}`; every other `ArrayRef`, `Vec` and `Alloc2` is
/// `{q}`-qualified. `use` names it the same way from outside.
fn picks(ns: &str, q: &str, target: &str) -> String {
    format!(
        r#"#include "dep.h"
namespace {ns} {{
template <typename EltTy> class Box {{
public:
  operator {q}ArrayRef<EltTy>() const {{ return {q}ArrayRef<EltTy>(); }}
  operator {q}ArrayRef<EltTy *>() const {{ return {q}ArrayRef<EltTy *>(); }}
  operator const {q}ArrayRef<EltTy> &() const {{ static {q}ArrayRef<EltTy> r; return r; }}
  operator other::ArrayRef<EltTy>() const {{ return other::ArrayRef<EltTy>(); }}
  operator {q}Vec<EltTy>() const {{ return {q}Vec<EltTy>(); }}
  operator {q}Vec<EltTy, {q}Alloc2>() const {{ return {q}Vec<EltTy, {q}Alloc2>(); }}
  int pick() const {{ return operator {target}().size(); }}
}};
template <typename EltTy> int use(const Box<EltTy> &b) {{ return b.operator {target}().size(); }}
}}
int main() {{
  {ns}::Box<int> b;
  return b.pick() + {ns}::use(b) == 0;
}}
"#
    )
}

fn verify_pick(name: &str, pre: &str, post: &str) -> (super::Out, Value) {
    verify_moved(name, &picks("legacy", "", pre), &picks("acme", "legacy::", post))
}

// The control: only the qualifier changes, so the pick verifies; so does a
// default template argument written out that the name already denoted.
#[test]
fn wp467_pick_respelled_with_a_qualifier_or_its_default_argument_verifies() {
    for (name, pre, post) in [
        ("wp467-pick-same", "ArrayRef<EltTy>", "legacy::ArrayRef<EltTy>"),
        ("wp467-pick-cref", "const ArrayRef<EltTy> &", "const legacy::ArrayRef<EltTy> &"),
        ("wp467-pick-default", "Vec<EltTy>", "legacy::Vec<EltTy, legacy::Alloc1>"),
    ] {
        let (out, report) = verify_pick(name, pre, post);
        assert_verified(&out, &report);
    }
}

// A real change of the denoted type stays a finding: a same-spelled
// template in another namespace, another specialisation, a cv or reference
// difference, a different default template argument.
#[test]
fn wp467_pick_of_another_denoted_type_is_refuted() {
    for (name, pre, post) in [
        ("wp467-pick-other-ns", "ArrayRef<EltTy>", "other::ArrayRef<EltTy>"),
        ("wp467-pick-other-spec", "ArrayRef<EltTy>", "legacy::ArrayRef<EltTy *>"),
        ("wp467-pick-cref-to-value", "const ArrayRef<EltTy> &", "legacy::ArrayRef<EltTy>"),
        ("wp467-pick-value-to-cref", "ArrayRef<EltTy>", "const legacy::ArrayRef<EltTy> &"),
        ("wp467-pick-default-arg", "Vec<EltTy>", "legacy::Vec<EltTy, legacy::Alloc2>"),
    ] {
        let (out, report) = verify_pick(name, pre, post);
        assert_refuted(&out, &report, "legacy::Box::pick() const");
        let use_name = "template <class> int legacy::use(const legacy::Box<type-parameter-0-0> &)";
        assert_refuted(&out, &report, use_name);
    }
}

/// An alias template in a conversion-function-id: `probe` is viable only
/// when `T::{member}` names a type (the alias drops its argument, so the
/// denoted type is `void *` either way; WP-336). `Ref` is an owned alias
/// template whose result is `{q}ArrayRef<{target}>`.
fn aliases(ns: &str, q: &str, member: &str, target: &str) -> String {
    format!(
        r#"#include "dep.h"
namespace {ns} {{
struct S {{
  operator void *() const {{ return nullptr; }}
}};
template <class T>
auto probe(const S &s, int) -> decltype(s.operator {q}void_t<typename T::{member}> *(), 1) {{
  return 1;
}}
template <class T> int probe(const S &, long) {{ return 2; }}
struct X {{
  using conv = int;
}};
template <class T> using Ref = {q}ArrayRef<{target}>;
template <typename EltTy> class Box {{
public:
  operator {q}ArrayRef<EltTy>() const {{ return {q}ArrayRef<EltTy>(); }}
  operator {q}ArrayRef<EltTy *>() const {{ return {q}ArrayRef<EltTy *>(); }}
  int pick() const {{ return operator Ref<EltTy>().size(); }}
}};
}}
int main() {{
  {ns}::Box<int> b;
  return {ns}::probe<{ns}::X>({ns}::S(), 0) + b.pick() != 2;
}}
"#
    )
}

// An alias template written with a qualifier keeps its identity and its
// arguments: the respelling verifies.
#[test]
fn wp467_alias_template_respelled_with_a_qualifier_verifies() {
    let (out, report) = verify_moved(
        "wp467-alias",
        &aliases("legacy", "", "conv", "T"),
        &aliases("acme", "legacy::", "conv", "T"),
    );
    assert_verified(&out, &report);
}

// The alias's argument is the substitution's operand although the denoted
// type drops it; the alias `Ref` denoting another type after the edit
// changes the denoted type.
#[test]
fn wp467_alias_operand_or_result_changed_is_refuted() {
    let probe =
        "template <class> decltype(s.operator void *() , 1) legacy::probe(const legacy::S &, int)";
    for (name, member, target, holder) in [
        ("wp467-alias-operand", "missing", "T", probe),
        ("wp467-alias-result", "conv", "T *", "legacy::Box::pick() const"),
    ] {
        let (out, report) = verify_moved(
            name,
            &aliases("legacy", "", "conv", "T"),
            &aliases("acme", "legacy::", member, target),
        );
        assert_refuted(&out, &report, holder);
    }
}

// Changing just the alias changes substitution even though both names
// take the same argument and denote void* whenever substitution succeeds.
#[test]
fn wp467_equal_result_and_arguments_do_not_hide_another_alias() {
    let source = |ns: &str, alias: &str| {
        format!(
            r#"#include "dep.h"
namespace {ns} {{
template<class U> using first_void = legacy::void_t<typename U::other>;
template<class...> using void2 = void;
template<class T> void observe(T t) {{ (void)t.operator {alias}<typename T::conv> *(); }}
}}
"#
        )
    };
    let pre = source("legacy", "legacy::void_t");
    let (out, report) = verify_moved("wp467-same-alias", &pre, &source("acme", "legacy::void_t"));
    assert_verified(&out, &report);
    for (tag, alias) in [("wp467-other-member", "first_void"), ("wp467-other-alias", "void2")] {
        let (out, report) = verify_moved(tag, &pre, &source("acme", alias));
        assert_refuted(&out, &report, "template <class> void legacy::observe(type-parameter-0-0)");
    }
}

/// A dependent conversion target: the template named depends on `Tr`.
/// `{using}` opens the namespace; the third conversion is to `{arr}<EltTy *>`.
fn dependent(ns: &str, q: &str, arr: &str, pick: &str, using: &str) -> String {
    format!(
        r#"#include "dep.h"
namespace {ns} {{
{using}
struct Traits {{
  template <class T> using Ref = {q}ArrayRef<T>;
  template <class T> using Other = other::ArrayRef<T>;
}};
template <typename Tr, typename EltTy> class Conv {{
public:
  operator typename Tr::template Ref<EltTy>() const {{ return {{}}; }}
  operator typename Tr::template Other<EltTy>() const {{ return {{}}; }}
  operator {arr}<EltTy *>() const {{ return {{}}; }}
  int pick() const {{ return operator {pick}().size(); }}
}};
}}
int main() {{
  {ns}::Conv<{ns}::Traits, int> c;
  return c.pick() == 0;
}}
"#
    )
}

// The template a dependent name names changes (`Ref` to `Other`), and a
// using-declaration makes the written `ArrayRef` denote `other::ArrayRef`
// after the edit: both stay findings. The control verifies.
#[test]
fn wp467_dependent_target_naming_another_template_is_refuted() {
    let dependent_pick = "typename Tr::template Ref<EltTy>";
    let pre = dependent("legacy", "", "ArrayRef", dependent_pick, "");
    let control = dependent("acme", "legacy::", "legacy::ArrayRef", dependent_pick, "");
    let (out, report) = verify_moved("wp467-dependent-same", &pre, &control);
    assert_verified(&out, &report);
    let other_pick = "typename Tr::template Other<EltTy>";
    let other = dependent("acme", "legacy::", "legacy::ArrayRef", other_pick, "");
    let (out, report) = verify_moved("wp467-dependent-other", &pre, &other);
    assert_refuted(&out, &report, "legacy::Conv::pick() const");
    let pre = dependent("legacy", "", "ArrayRef", "ArrayRef<EltTy *>", "");
    let using =
        dependent("acme", "legacy::", "ArrayRef", "ArrayRef<EltTy *>", "using other::ArrayRef;");
    let (out, report) = verify_moved("wp467-using-other", &pre, &using);
    assert_refuted(&out, &report, "legacy::Conv::pick() const");
}
