//! Programs on which GCC and Clang are known to differ. Nothing moves in
//! them. Each value is that of the compiler, at C++20 and C++23.

use super::oracle::{self, image::GCCS, image::differs};
use super::{STANDARDS, proc, returned, scratch};

/// What each compiler does with a program: the value it returns, or `None`
/// where the compiler or its linker rejects it. `says` is part of the
/// difference the lane must report for both GCCs.
struct Known {
    name: &'static str,
    text: &'static str,
    clang: Option<i32>,
    gcc: Option<i32>,
    says: &'static str,
}

fn check(programs: &[Known]) {
    let dir = scratch("wp648-known");
    for Known { name, text, clang, gcc, says } in programs {
        for standard in STANDARDS {
            let _known = differs(&GCCS, says);
            assert_eq!(returned(&dir, standard, text), *clang, "{name} {standard}");
            if clang.is_some() {
                continue;
            }
            // The lane does not run a program that Clang rejects.
            for subject in GCCS.iter().filter_map(|gcc| oracle::find_subject(&[gcc])) {
                let program = dir.join("gcc-alone");
                let mut build = subject.command();
                build.env("PATH", std::env::var_os("PATH").unwrap()).args([standard, "-O2"]);
                let status = build.arg(dir.join("m.cpp")).arg("-o").arg(&program).status().unwrap();
                let value = status.success().then(|| proc::program(&program).status().unwrap());
                let value = value.map(|status| status.code().unwrap());
                assert_eq!(value, *gcc, "{name} {standard} {}", subject.path().display());
            }
        }
    }
}

/// `f` is defined between the first use of a variable of a template and the
/// end of the unit. Clang instantiates the variable at the end, where `f` is a
/// constant expression, and initializes it statically. With GCC the program
/// calls `f` when it starts.
#[test]
fn a_variable_instantiated_before_its_initializer_is_constant() {
    const SAYS: &str = "exit status: 55, \"\"; Clang's: exit status: 30,";
    let known = |name, text| Known { name, text, clang: Some(30), gcc: Some(55), says: SAYS };
    check(&[
        known(
            "t01_vt_implicit",
            "constexpr int f(int);
template <class T> int m = f(T());
int x = m<int>;
constexpr int f(int) { return __builtin_is_constant_evaluated() ? 30 : 55; }
int main() { return m<int>; }
",
        ),
        known(
            "t03_member",
            "constexpr int f(int);
template <class T> struct X { static int m; };
template <class T> int X<T>::m = f(T());
int x = X<int>::m;
constexpr int f(int) { return __builtin_is_constant_evaluated() ? 30 : 55; }
int main() { return X<int>::m; }
",
        ),
        known(
            "t05_member_inline",
            "constexpr int f(int);
template <class T> struct X { inline static int m = f(T()); };
int x = X<int>::m;
constexpr int f(int) { return __builtin_is_constant_evaluated() ? 30 : 55; }
int main() { return X<int>::m; }
",
        ),
    ]);
}

/// The definition of a constant of a template comes after its use. Clang
/// emits no definition of it, and the link fails.
#[test]
fn a_constant_of_a_template_defined_after_its_use() {
    let known = |name, text, says| Known { name, text, clang: None, gcc: Some(9), says };
    check(&[
        known(
            "r05_late_var_template_def",
            "template <class T> extern const int vt;
int v = vt<int>;
template <class T> const int vt = 9;
int main() { return v; }
",
            "undefined symbol: vt<int>",
        ),
        known(
            "r06_late_member_template_def",
            "template <class T> struct S { static const int a; };
int v = S<int>::a;
template <class T> const int S<T>::a = 9;
int main() { return v; }
",
            "undefined symbol: S<int>::a",
        ),
    ]);
}

/// Clang has folded the address of `w` to a value that is not null before it
/// sees that `w` is weak.
#[test]
fn a_variable_declared_weak_after_its_use() {
    check(&[Known {
        name: "r13_weak_later",
        text: "extern int w;
bool v = &w != nullptr;
extern int w __attribute__((weak));
int main() { return v; }
",
        clang: Some(1),
        gcc: None,
        says: "declared weak after being used",
    }]);
}

/// A comparison of a class template that is defaulted outside its class.
/// Clang finds the operators of the members by argument-dependent lookup
/// only. GCC looks them up at the `= default` too, as the standard says
/// ([class.compare.default]/1).
#[test]
fn a_comparison_defaulted_out_of_its_class_template() {
    const OTHER: &str = "exit status: 50, \"\"; Clang's: exit status: 7,";
    const NONE: &str = "'operator==' that is neither visible in the template definition nor \
                        found by argument-dependent lookup";
    let other = |name, text| Known { name, text, clang: Some(7), gcc: Some(50), says: OTHER };
    let none = |name, text| Known { name, text, clang: None, gcc: Some(7), says: NONE };
    check(&[
        other(
            "better than the global template",
            "struct E { int v; };
template <class T> bool operator==(const T &, const T &) { return true; }
namespace n {
bool operator==(const E &, const E &) { return false; }
template <class T> struct L { T m; bool operator==(const L &) const; };
template <class T> bool L<T>::operator==(const L &) const = default;
}
int main() { return n::L<E>{} == n::L<E>{} ? 7 : 50; }
",
        ),
        other(
            "declared between the class and the default",
            "struct E { int v; };
template <class T> bool operator==(const T &, const T &) { return true; }
namespace n {
template <class T> struct L { T m; bool operator==(const L &) const; };
bool operator==(const E &, const E &) { return false; }
template <class T> bool L<T>::operator==(const L &) const = default;
}
int main() { return n::L<E>{} == n::L<E>{} ? 7 : 50; }
",
        ),
        other(
            "member class template",
            "struct E { int v; };
template <class T> bool operator==(const T &, const T &) { return true; }
namespace n {
bool operator==(const E &, const E &) { return false; }
template <class T> struct S {
  template <class U> struct L { T m; U u; bool operator==(const L &) const; };
};
template <class T> template <class U>
bool S<T>::L<U>::operator==(const L &) const = default;
}
int main() { return n::S<E>::L<int>{} == n::S<E>::L<int>{} ? 7 : 50; }
",
        ),
        none(
            "no operator by argument-dependent lookup",
            "namespace e { struct E { int v; }; }
bool operator==(e::E, e::E) { return true; }
template <class T> struct L { T m; bool operator==(const L &) const; };
template <class T> bool L<T>::operator==(const L &) const = default;
int main() { return L<e::E>{} == L<e::E>{} ? 7 : 50; }
",
        ),
        none(
            "three-way",
            "#include <compare>
namespace e { struct E { int v; }; }
std::strong_ordering operator<=>(e::E a, e::E b) { return a.v <=> b.v; }
bool operator==(e::E a, e::E b) { return a.v == b.v; }
template <class T> struct L { T m; std::strong_ordering operator<=>(const L &) const; };
template <class T> std::strong_ordering L<T>::operator<=>(const L &) const = default;
int main() { return L<e::E>{{1}} < L<e::E>{{2}} ? 7 : 50; }
",
        ),
    ]);
}

/// An object that a macro constructs takes `source_location::current()` as a
/// default argument. Clang gives the end of the expansion, GCC its start.
#[test]
fn a_location_of_a_call_written_by_a_macro() {
    check(&[Known {
        name: "where",
        text: "#include <source_location>
struct Error {
  std::source_location at;
  Error(int, std::source_location at = std::source_location::current()) : at(at) {}
};
#define ERROR(x) (Error(x))
#line 1
int main() { return ERROR(
  1).at.line(); }
",
        clang: Some(2),
        gcc: Some(1),
        says: "exit status: 1, \"\"; Clang's: exit status: 2,",
    }]);
}
