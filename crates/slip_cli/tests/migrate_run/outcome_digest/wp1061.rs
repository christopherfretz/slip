//! WP-1061, `docs/wp/WP-1061.md`: what the front end's WP-6973 brings to a run that decides
//! by the outcome digest. An unused default argument may leave a completeness check unmade,
//! and in an instantiation a temporary that a reference extends has its destructor.
use super::super::emitted_images::gccs;
use super::super::equal_undecided::value;
use super::wp982::{Run, published, refused_beside};
use super::*;

/// Clang at C++17 and each GCC that is there at gnu++23.
pub(super) fn compilers(test: &str) -> Vec<(Compiler, &'static str)> {
    let gccs = gccs(test).into_iter().map(|gcc| (gcc, "gnu++23"));
    std::iter::once((clang(), "c++17")).chain(gccs).collect()
}

/// `m.cpp` and `b.cpp` include `header`. Both are accepted, by an equal digest each, and in
/// every published file `legacy` is `acme` everywhere. The program returns 0 before and after.
fn equal(tag: &str, header: &str, main: &str, other: &str, by: &(Compiler, &str)) {
    let more = [("own.h", header), ("b.cpp", other)];
    let tag = format!("wp1061-{tag}");
    let run = Run { tag: &tag, dep: "", main, policy: "", more: &more };
    let (compiler, standard) = by;
    let ended = run.by(compiler, standard, &ONLY);
    let at = format!("{tag}, {} at {standard}: {}", compiler.name, ended.out);
    published(&ended, compiler, standard, [0, 0]);
    assert_eq!(ended.table("accepted", "equal"), 2, "{at}");
    for (file, source) in [("m.cpp", main), ("own.h", header), ("b.cpp", other)] {
        let image = fs::read_to_string(ended.ran.root.join("image").join(file)).unwrap();
        assert_eq!(image, source.replace("legacy", "acme"), "{file}, {at}");
    }
}

/// `B` stays undefined and nothing calls `f`, so nothing needs the assertion in the deleter.
/// `CONSTEXPR` stands where the library has `constexpr` from C++23 on.
const HELD: &str = "#pragma once
namespace legacy {
template <class T> struct Delete {
  CONSTEXPR void operator()(T *p) const {
    static_assert(sizeof(T) > 0, \"incomplete\");
    delete p;
  }
};
template <class T> struct Ptr {
  T *p = nullptr;
  constexpr Ptr(decltype(nullptr)) {}
  CONSTEXPR ~Ptr() { if (p) Delete<T>()(p); }
};
struct B;
void f(Ptr<B> b = nullptr);
int twice(int n);
}\n";

/// The front end refused both readers in the `constexpr` form before: `invalid application of
/// 'sizeof' to an incomplete type 'legacy::B'`. Clang does so still, so only GCC is asked for
/// that form. The other one is a control.
#[test]
fn wp1061_a_completeness_check_that_nothing_needs_is_published() {
    let main = "#include \"own.h\"\nint main() { return legacy::twice(7) - 14; }\n";
    let other = "#include \"own.h\"\nint legacy::twice(int n) { return 2 * n; }\n";
    for by in compilers("wp1061_a_completeness_check_that_nothing_needs_is_published") {
        equal("held", &HELD.replace("CONSTEXPR ", ""), main, other, &by);
        if by.0.name != "clang" {
            equal("held-constexpr", &HELD.replace("CONSTEXPR", "constexpr"), main, other, &by);
        }
    }
}

/// Three forms of a reference in a template that extends a temporary. `mk()` does not depend
/// on the template, and `m.cpp` uses the destructor of `V<int>` nowhere else.
const EXTENDED: &str = "#pragma once
namespace legacy {
template <class T> struct V {
  T *gone;
  ~V() { ++*gone; }
};
extern int gone;
V<int> mk();
template <class T> int local() {
  auto &&r = mk();
  return *r.gone;
}
template <class T> int loop() {
  for (auto &&r = mk(); true;) return *r.gone;
}
template <class T> int bound() {
  auto &&[p] = mk();
  return *p;
}
}\n";

/// The program counts the destructors that ran: each function reads the count before its own.
#[test]
fn wp1061_an_extended_temporary_in_an_instantiation_is_published() {
    let main = "#include \"own.h\"
int main() {
  int read = legacy::local<int>();
  read = 10 * read + legacy::loop<int>();
  read = 10 * read + legacy::bound<int>();
  return read == 12 && legacy::gone == 3 ? 0 : 1;
}\n";
    let other = "#include \"own.h\"
int legacy::gone = 0;
legacy::V<int> legacy::mk() { return {&gone}; }\n";
    for by in compilers("wp1061_an_extended_temporary_in_an_instantiation_is_published") {
        equal("extended", EXTENDED, main, other, &by);
    }
}

/// The class of the temporary is another one after the move. A read-only macro names it, so
/// no edit can qualify the name: it finds `legacy::V` before, and `acme::V` where the
/// function is then, whose destructor counts by two. Nothing is published.
#[test]
fn wp1061_an_extended_temporary_with_another_destructor_is_refused() {
    let dep = "#pragma once
inline int gone = 0;
namespace legacy { template <class T> struct V { T *p; ~V() { *p += 1; } }; }
namespace acme { template <class T> struct V { T *p; ~V() { *p += 2; } }; }
#define MADE() V<int>{&gone}\n";
    let main = "#include \"dep/dep.h\"
namespace legacy {
template <class T> void use() { auto &&r = MADE(); }
}
int main() { legacy::use<int>(); return gone - 1; }\n";
    let run = Run { tag: "wp1061-another", dep, main, policy: "", more: &[] };
    for (compiler, standard) in
        compilers("wp1061_an_extended_temporary_with_another_destructor_is_refused")
    {
        let ended = run.by(&compiler, standard, &ONLY);
        let at = format!("{} at {standard}: {}", compiler.name, ended.out);
        refused_beside(&ended, &ONLY, &["Changed", "DerivedChanged"]);
        for item in rows(ended.conflicts.as_ref().unwrap(), "items") {
            let reader = get_str(get_field(item, "readers").unwrap(), "witness").unwrap();
            assert!(reader.ends_with("/src/m.cpp"), "{at}: {item:?}");
            for record in records(item) {
                assert!(get_str(record, "entity").unwrap().contains("legacy::use"), "{at}");
            }
        }
        assert_eq!(ended.table("refused", "different"), 1, "{at}");
        // The image that is refused builds, and returns something else.
        let image = ended.ran.root.join("by-hand");
        fs::create_dir_all(image.join("dep")).unwrap();
        fs::write(image.join("dep/dep.h"), dep).unwrap();
        fs::write(image.join("m.cpp"), main.replace("legacy", "acme")).unwrap();
        let values = [&ended.ran.root.join("src"), &image]
            .map(|tree| value(&compiler, standard, tree, "-O0"));
        assert_eq!(values, [0, 1], "{at}");
    }
}
