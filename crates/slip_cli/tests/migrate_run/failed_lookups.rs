//! An argument-dependent lookup in a template argument that fails to deduce,
//! before the move and after it. A read-only header opens the destination, so
//! the moved class brings in what that header declares there.
use super::argument_texts::{Files, by_gcc, returns};
use super::wp571_split::{LADDERS, migrate_at};
use super::*;

const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];

/// To complete `Starts<int>` instantiates `Start<int>::v` ahead of
/// `Start<long>::v`, and the later of the two initializers sets `n`.
const START: &str = "#pragma once
inline int n = 7;
template <class T> struct Start { static int v; };
template <class T> int Start<T>::v = (n = sizeof(T) == 4 ? 7 : 50);
template <class T> struct Starts { char c[&Start<T>::v ? 1 : 2]; };
";

/// `toJSON(*(const T *)nullptr)` with `T = Ref` selects the owned template,
/// which returns `int`. So the deduction fails, and `k` is 7.
const OWN: &str = "#include \"dep/d.h\"
#include <type_traits>

namespace legacy {
struct Ref { int n = 3; };
template <class T> int toJSON(const T &) { return 9; }
namespace json {
class Value;
template <class T> struct Opt { T t; };
template <class T> Value toJSON(const Opt<T> &o);
class Value {
public:
  int k = 0;
  explicit Value(int i) : k(i) {}
  template <class T, class = std::enable_if_t<std::is_same_v<Value, decltype(toJSON(*(const T *)nullptr))>>,
            Value * = nullptr>
  Value(const T &v) : k(40) {}
  template <class T> Value(const T &v, ...) : k(7) {}
};
template <class T> Value toJSON(const Opt<T> &o) { return Value(int(o.t) + 1); }
}
}
using namespace legacy;

int use() { Ref r; json::Value v(r); return v.k; }
int *b = &Start<long>::v;
int *a = &Start<int>::v;
int z = sizeof(Starts<int>);
int main() { return use() == 7 ? n : 9; }
";

/// `declared` is what the read-only header has in `acme`. The program returns
/// 7, and `moved` after a move of the whole namespace by hand. The engine and
/// the ladders publish nothing. The ordinary run is not asked here: on main it
/// publishes 50 for the wrong move, which #445 cures.
fn publishes_nothing(tag: &str, declared: &str, moved: i32) {
    let files: Files = vec![
        ("dep/d.h", format!("{START}namespace acme {{ {declared} }}\n")),
        ("m.cpp", OWN.into()),
    ];
    let mut whole = files.clone();
    whole[1].1 = OWN.replace("legacy", "acme");
    let root = test_root(&format!("failed-lookups-{tag}"));
    for standard in STANDARDS {
        for (files, value) in [(&files, 7), (&whole, moved)] {
            assert_eq!(by_gcc(&root, standard, files), value, "{tag} {standard}");
            let clang = oracle::oracle().link();
            assert_eq!(returns(clang, &root, standard, files), value, "{tag} {standard}");
        }
        for (options, stop) in
            [(&["--judged-control"][..], "rejected"), (LADDERS, "reader_not_accepted")]
        {
            let tag = format!("failed-lookups-{tag}-{standard}{}", options.concat());
            let extra = [("dep/d.h", &*files[0].1)];
            let run = migrate_at(standard, &tag, OWN, &extra, "", options, None);
            assert_eq!((run.code, run.stop(), &*run.patch), (7, stop, ""), "{tag}");
        }
    }
}

/// The candidate of the header takes no `Ref` and loses, but the attempt
/// completes `Starts<int>`, and the moved program returns 50.
#[test]
fn a_candidate_that_lost_to_a_selected_function_is_not_published() {
    publishes_nothing("tried", "int toJSON(const Starts<int> &);", 50);
}

/// The candidate changes nothing. The move is right and is refused today: a
/// cure turns this test, and never the one above.
#[test]
fn right_but_refused_a_candidate_without_an_effect_is_not_published() {
    publishes_nothing("not-viable", "int toJSON(void *);", 7);
}
