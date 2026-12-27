//! A type-trait builtin querying a constrained constructor or other special
//! member must be rejected whenever the trait's value changes, even when the
//! front end's substitution key for the holding variable is unchanged. Both
//! the stored trait result on the instantiated `TypeTraitExpr` and the
//! variable's evaluated value protect constant-expression variables, while
//! four non-constant forms rely on the stored trait result alone.
use std::fs;
use std::path::Path;

use super::{case_scratch::Scratch, common, json_string, oracle, path_str, proc, slip};

const STANDARDS: [&str; 2] = ["c++20", "c++23"];

#[derive(Clone, Copy)]
struct HandTraitCase {
    name: &'static str,
    pre: &'static str,
    post: &'static str,
    /// Substring of a finding name that must appear (the trait-bearing
    /// variable, member, or function — never only the edited `cv`).
    expected_finding: &'static str,
    pre_exit: i32,
    post_exit: i32,
    /// False only for Clang/GCC-14 builtins absent in GCC 13 (`__is_destructible`).
    gcc13_supported: bool,
}

#[derive(Clone, Copy)]
struct MigrationTraitCase {
    name: &'static str,
    pre: &'static str,
    post: &'static str,
    rule: &'static str,
    expect_accept: bool,
    expected_finding: Option<&'static str>,
    pre_exit: i32,
    post_exit: i32,
}

/// Hand-image trait cases: constexpr variable template, six constraint-operand
/// shapes, seven trait/library shapes, concept, and `requires { typename S<T>::type; }`
/// (direct `requires { typename S<T>; }` is in `requires_typename_template_id.rs`).
const HAND_CASES: &[HandTraitCase] = &[
    // Direct `__is_constructible(T)` through a constexpr variable template.
    HandTraitCase {
        name: "is-constructible-constexpr-var-template",
        pre: "\
constexpr bool cv = true;
template <class T> struct G { G() requires (cv) {} };
template <class T> constexpr bool dc = __is_constructible(T);
const int r = dc<G<int>>;
int main() { return r; }
",
        post: "\
constexpr bool cv = false;
template <class T> struct G { G() requires (cv) {} };
template <class T> constexpr bool dc = __is_constructible(T);
const int r = dc<G<int>>;
int main() { return r; }
",
        expected_finding: "dc<G<int>>",
        pre_exit: 1,
        post_exit: 0,
        gcc13_supported: true,
    },
    // Constraint reads an enumerator.
    HandTraitCase {
        name: "constraint-reads-enumerator",
        pre: "\
enum Flag { kOk = 1 };
template <class T> struct G { G() requires (kOk != 0) {} };
template <class T> constexpr bool dc = __is_constructible(T);
const int r = dc<G<int>>;
int main() { return r; }
",
        post: "\
enum Flag { kOk = 0 };
template <class T> struct G { G() requires (kOk != 0) {} };
template <class T> constexpr bool dc = __is_constructible(T);
const int r = dc<G<int>>;
int main() { return r; }
",
        expected_finding: "dc<G<int>>",
        pre_exit: 1,
        post_exit: 0,
        gcc13_supported: true,
    },
    // Constraint reads `sizeof`.
    HandTraitCase {
        name: "constraint-reads-sizeof",
        pre: "\
struct Box { char bytes[4]; };
template <class T> struct G { G() requires (sizeof(Box) > 2) {} };
template <class T> constexpr bool dc = __is_constructible(T);
const int r = dc<G<int>>;
int main() { return r; }
",
        post: "\
struct Box { char bytes[1]; };
template <class T> struct G { G() requires (sizeof(Box) > 2) {} };
template <class T> constexpr bool dc = __is_constructible(T);
const int r = dc<G<int>>;
int main() { return r; }
",
        expected_finding: "dc<G<int>>",
        pre_exit: 1,
        post_exit: 0,
        gcc13_supported: true,
    },
    // Constraint reads a static data member.
    HandTraitCase {
        name: "constraint-reads-static-data-member",
        pre: "\
struct Config { static constexpr bool ok = true; };
template <class T> struct G { G() requires (Config::ok) {} };
template <class T> constexpr bool dc = __is_constructible(T);
const int r = dc<G<int>>;
int main() { return r; }
",
        post: "\
struct Config { static constexpr bool ok = false; };
template <class T> struct G { G() requires (Config::ok) {} };
template <class T> constexpr bool dc = __is_constructible(T);
const int r = dc<G<int>>;
int main() { return r; }
",
        expected_finding: "dc<G<int>>",
        pre_exit: 1,
        post_exit: 0,
        gcc13_supported: true,
    },
    // Constraint reads a function call.
    HandTraitCase {
        name: "constraint-reads-function-call",
        pre: "\
constexpr bool ok() { return true; }
template <class T> struct G { G() requires (ok()) {} };
template <class T> constexpr bool dc = __is_constructible(T);
const int r = dc<G<int>>;
int main() { return r; }
",
        post: "\
constexpr bool ok() { return false; }
template <class T> struct G { G() requires (ok()) {} };
template <class T> constexpr bool dc = __is_constructible(T);
const int r = dc<G<int>>;
int main() { return r; }
",
        expected_finding: "dc<G<int>>",
        pre_exit: 1,
        post_exit: 0,
        gcc13_supported: true,
    },
    // Constraint reads a function template specialization.
    HandTraitCase {
        name: "constraint-reads-function-template-specialization",
        pre: "\
template <class U> constexpr bool ok() { return true; }
template <class T> struct G { G() requires (ok<T>()) {} };
template <class T> constexpr bool dc = __is_constructible(T);
const int r = dc<G<int>>;
int main() { return r; }
",
        post: "\
template <class U> constexpr bool ok() { return false; }
template <class T> struct G { G() requires (ok<T>()) {} };
template <class T> constexpr bool dc = __is_constructible(T);
const int r = dc<G<int>>;
int main() { return r; }
",
        expected_finding: "dc<G<int>>",
        pre_exit: 1,
        post_exit: 0,
        gcc13_supported: true,
    },
    // Constraint reads a default argument.
    HandTraitCase {
        name: "constraint-reads-default-argument",
        pre: "\
constexpr bool ok(bool b = true) { return b; }
template <class T> struct G { G() requires (ok()) {} };
template <class T> constexpr bool dc = __is_constructible(T);
const int r = dc<G<int>>;
int main() { return r; }
",
        post: "\
constexpr bool ok(bool b = false) { return b; }
template <class T> struct G { G() requires (ok()) {} };
template <class T> constexpr bool dc = __is_constructible(T);
const int r = dc<G<int>>;
int main() { return r; }
",
        expected_finding: "dc<G<int>>",
        pre_exit: 1,
        post_exit: 0,
        gcc13_supported: true,
    },
    // `__is_assignable` with a constrained assignment operator.
    HandTraitCase {
        name: "trait-is-assignable",
        pre: "\
constexpr bool cv = true;
template <class T> struct G { G &operator=(int) requires (cv) { return *this; } };
template <class T> constexpr bool dc = __is_assignable(T &, int);
const int r = dc<G<int>>;
int main() { return r; }
",
        post: "\
constexpr bool cv = false;
template <class T> struct G { G &operator=(int) requires (cv) { return *this; } };
template <class T> constexpr bool dc = __is_assignable(T &, int);
const int r = dc<G<int>>;
int main() { return r; }
",
        expected_finding: "dc<G<int>>",
        pre_exit: 1,
        post_exit: 0,
        gcc13_supported: true,
    },
    // `__is_destructible` (constrained destructor; Clang builtin,
    // plus `std::is_destructible_v` below for both Clang 19 and GCC 13).
    HandTraitCase {
        name: "trait-is-destructible-constrained-dtor",
        pre: "\
constexpr bool cv = true;
template <class T> struct G {
  ~G() requires (cv) = default;
  ~G() requires (!cv) = delete;
};
template <class T> constexpr bool dc = __is_destructible(T);
const int r = dc<G<int>>;
int main() { return r; }
",
        post: "\
constexpr bool cv = false;
template <class T> struct G {
  ~G() requires (cv) = default;
  ~G() requires (!cv) = delete;
};
template <class T> constexpr bool dc = __is_destructible(T);
const int r = dc<G<int>>;
int main() { return r; }
",
        expected_finding: "dc<G<int>>",
        pre_exit: 1,
        post_exit: 0,
        gcc13_supported: false,
    },
    HandTraitCase {
        name: "library-is-destructible-v-constrained-dtor",
        pre: "\
#include <type_traits>
constexpr bool cv = true;
template <class T> struct G {
  ~G() requires (cv) = default;
  ~G() requires (!cv) = delete;
};
const int r = std::is_destructible_v<G<int>>;
int main() { return r; }
",
        post: "\
#include <type_traits>
constexpr bool cv = false;
template <class T> struct G {
  ~G() requires (cv) = default;
  ~G() requires (!cv) = delete;
};
const int r = std::is_destructible_v<G<int>>;
int main() { return r; }
",
        expected_finding: "std::is_destructible_v<G<int>>",
        pre_exit: 1,
        post_exit: 0,
        gcc13_supported: true,
    },
    // `__is_convertible` with a constrained conversion function.
    HandTraitCase {
        name: "trait-is-convertible-constrained-conv",
        pre: "\
constexpr bool cv = true;
struct Dst {};
template <class T> struct G { operator Dst() const requires (cv) { return {}; } };
template <class T> constexpr bool dc = __is_convertible(T, Dst);
const int r = dc<G<int>>;
int main() { return r; }
",
        post: "\
constexpr bool cv = false;
struct Dst {};
template <class T> struct G { operator Dst() const requires (cv) { return {}; } };
template <class T> constexpr bool dc = __is_convertible(T, Dst);
const int r = dc<G<int>>;
int main() { return r; }
",
        expected_finding: "dc<G<int>>",
        pre_exit: 1,
        post_exit: 0,
        gcc13_supported: true,
    },
    // `__is_nothrow_constructible` with constrained noexcept constructors.
    HandTraitCase {
        name: "trait-is-nothrow-constructible",
        pre: "\
constexpr bool cv = true;
template <class T> struct G {
  G() noexcept requires (cv) {}
  G() noexcept(false) requires (!cv) {}
};
template <class T> constexpr bool dc = __is_nothrow_constructible(T);
const int r = dc<G<int>>;
int main() { return r; }
",
        post: "\
constexpr bool cv = false;
template <class T> struct G {
  G() noexcept requires (cv) {}
  G() noexcept(false) requires (!cv) {}
};
template <class T> constexpr bool dc = __is_nothrow_constructible(T);
const int r = dc<G<int>>;
int main() { return r; }
",
        expected_finding: "dc<G<int>>",
        pre_exit: 1,
        post_exit: 0,
        gcc13_supported: true,
    },
    // `__is_trivially_constructible` with constrained defaulted/user constructors.
    HandTraitCase {
        name: "trait-is-trivially-constructible",
        pre: "\
constexpr bool cv = true;
template <class T> struct G {
  G() requires (cv) = default;
  G() requires (!cv) {}
};
template <class T> constexpr bool dc = __is_trivially_constructible(T);
const int r = dc<G<int>>;
int main() { return r; }
",
        post: "\
constexpr bool cv = false;
template <class T> struct G {
  G() requires (cv) = default;
  G() requires (!cv) {}
};
template <class T> constexpr bool dc = __is_trivially_constructible(T);
const int r = dc<G<int>>;
int main() { return r; }
",
        expected_finding: "dc<G<int>>",
        pre_exit: 1,
        post_exit: 0,
        gcc13_supported: true,
    },
    // Library `std::is_default_constructible_v` on a constrained constructor.
    HandTraitCase {
        name: "library-is-default-constructible-v",
        pre: "\
#include <type_traits>
constexpr bool cv = true;
template <class T> struct G { G() requires (cv) {} };
const int r = std::is_default_constructible_v<G<int>>;
int main() { return r; }
",
        post: "\
#include <type_traits>
constexpr bool cv = false;
template <class T> struct G { G() requires (cv) {} };
const int r = std::is_default_constructible_v<G<int>>;
int main() { return r; }
",
        expected_finding: "std::is_default_constructible_v<G<int>>",
        pre_exit: 1,
        post_exit: 0,
        gcc13_supported: true,
    },
    // Library `std::is_constructible_v` on a constrained constructor.
    HandTraitCase {
        name: "library-is-constructible-v",
        pre: "\
#include <type_traits>
constexpr bool cv = true;
template <class T> struct G { G() requires (cv) {} };
const int r = std::is_constructible_v<G<int>>;
int main() { return r; }
",
        post: "\
#include <type_traits>
constexpr bool cv = false;
template <class T> struct G { G() requires (cv) {} };
const int r = std::is_constructible_v<G<int>>;
int main() { return r; }
",
        expected_finding: "std::is_constructible_v<G<int>>",
        pre_exit: 1,
        post_exit: 0,
        gcc13_supported: true,
    },
    // Trait asked through a concept.
    HandTraitCase {
        name: "asked-through-concept",
        pre: "\
constexpr bool cv = true;
template <class T> struct G { G() requires (cv) {} };
template <class T> concept CanConstruct = __is_constructible(T);
template <class T> constexpr bool dc = CanConstruct<T>;
const int r = dc<G<int>>;
int main() { return r; }
",
        post: "\
constexpr bool cv = false;
template <class T> struct G { G() requires (cv) {} };
template <class T> concept CanConstruct = __is_constructible(T);
template <class T> constexpr bool dc = CanConstruct<T>;
const int r = dc<G<int>>;
int main() { return r; }
",
        expected_finding: "dc<G<int>>",
        pre_exit: 1,
        post_exit: 0,
        gcc13_supported: true,
    },
    // Partial specialization probed via `requires { typename S<T>::type; }`
    // (both inside the constructor requires-clause and as the variable initializer).
    HandTraitCase {
        name: "asked-through-requires-typename",
        pre: "\
constexpr bool cv = true;
template <class T> struct S;
template <class T> requires (cv) struct S<T> { using type = T; };
template <class T> struct G { G() requires requires { typename S<T>::type; } {} };
template <class T> constexpr bool dc = __is_constructible(T);
const int r = dc<G<int>>;
int main() { return r; }
",
        post: "\
constexpr bool cv = false;
template <class T> struct S;
template <class T> requires (cv) struct S<T> { using type = T; };
template <class T> struct G { G() requires requires { typename S<T>::type; } {} };
template <class T> constexpr bool dc = __is_constructible(T);
const int r = dc<G<int>>;
int main() { return r; }
",
        expected_finding: "dc<G<int>>",
        pre_exit: 1,
        post_exit: 0,
        gcc13_supported: true,
    },
    HandTraitCase {
        name: "asked-through-direct-requires-typename",
        pre: "\
constexpr bool cv = true;
template <class T> struct S;
template <class T> requires (cv) struct S<T> { using type = T; };
template <class T> constexpr bool dc = requires { typename S<T>::type; };
const int r = dc<int>;
int main() { return r; }
",
        post: "\
constexpr bool cv = false;
template <class T> struct S;
template <class T> requires (cv) struct S<T> { using type = T; };
template <class T> constexpr bool dc = requires { typename S<T>::type; };
const int r = dc<int>;
int main() { return r; }
",
        expected_finding: "dc<int>",
        pre_exit: 1,
        post_exit: 0,
        gcc13_supported: true,
    },
];

/// The four forms without an evaluated value (neither before nor after),
/// where the stored trait result on the instantiated `TypeTraitExpr` is the
/// sole guard on the trait-bearing unit.
const NO_EVAL_CASES: &[HandTraitCase] = &[
    HandTraitCase {
        name: "no-eval-nonconst-var-template",
        pre: "\
constexpr bool cv = true;
template <class T> struct G { G() requires (cv) {} };
template <class T> bool dc = __is_constructible(T);
int main() { return dc<G<int>>; }
",
        post: "\
constexpr bool cv = false;
template <class T> struct G { G() requires (cv) {} };
template <class T> bool dc = __is_constructible(T);
int main() { return dc<G<int>>; }
",
        expected_finding: "dc<G<int>>",
        pre_exit: 1,
        post_exit: 0,
        gcc13_supported: true,
    },
    HandTraitCase {
        name: "no-eval-static-inline-member",
        pre: "\
constexpr bool cv = true;
template <class T> struct G { G() requires (cv) {} };
template <class T> struct Box { static inline bool dc = __is_constructible(T); };
int main() { return Box<G<int>>::dc; }
",
        post: "\
constexpr bool cv = false;
template <class T> struct G { G() requires (cv) {} };
template <class T> struct Box { static inline bool dc = __is_constructible(T); };
int main() { return Box<G<int>>::dc; }
",
        expected_finding: "Box<G<int>>::dc",
        pre_exit: 1,
        post_exit: 0,
        gcc13_supported: true,
    },
    HandTraitCase {
        name: "no-eval-local-var-in-instantiated-body",
        pre: "\
constexpr bool cv = true;
template <class T> struct G { G() requires (cv) {} };
template <class T> bool dc = __is_constructible(T);
template <class T> int read_local() { const bool l = dc<G<T>>; return l; }
int main() { return read_local<int>(); }
",
        post: "\
constexpr bool cv = false;
template <class T> struct G { G() requires (cv) {} };
template <class T> bool dc = __is_constructible(T);
template <class T> int read_local() { const bool l = dc<G<T>>; return l; }
int main() { return read_local<int>(); }
",
        expected_finding: "dc<G<int>>",
        pre_exit: 1,
        post_exit: 0,
        gcc13_supported: true,
    },
    HandTraitCase {
        name: "no-eval-local-var-direct-trait",
        pre: "\
constexpr bool cv = true;
template <class T> struct G { G() requires (cv) {} };
template <class T> int read_local_direct() { const bool l = __is_constructible(G<T>); return l; }
int main() { return read_local_direct<int>(); }
",
        post: "\
constexpr bool cv = false;
template <class T> struct G { G() requires (cv) {} };
template <class T> int read_local_direct() { const bool l = __is_constructible(G<T>); return l; }
int main() { return read_local_direct<int>(); }
",
        expected_finding: "read_local_direct<int>()",
        pre_exit: 1,
        post_exit: 0,
        gcc13_supported: true,
    },
    HandTraitCase {
        name: "no-eval-nonconstexpr-fn-template",
        pre: "\
constexpr bool cv = true;
template <class T> struct G { G() requires (cv) {} };
template <class T> int check_ctor() { return __is_constructible(G<T>); }
const int r = check_ctor<int>();
int main() { return r; }
",
        post: "\
constexpr bool cv = false;
template <class T> struct G { G() requires (cv) {} };
template <class T> int check_ctor() { return __is_constructible(G<T>); }
const int r = check_ctor<int>();
int main() { return r; }
",
        expected_finding: "check_ctor<int>()",
        pre_exit: 1,
        post_exit: 0,
        gcc13_supported: true,
    },
];

/// Migration forms where no initializer is edited — the move makes
/// either the constraint or the trait's argument find another entity, plus the
/// right twin that keeps the same resolution and is accepted.
const MIGRATION_CASES: &[MigrationTraitCase] = &[
    // Wrong migration A: `legacy::G` moves to `acme::G` while `legacy::cv`
    // stays, so `requires (cv)` inside `acme` finds `dep::cv` (false) through
    // `using namespace dep;` instead of `legacy::cv` (true). No initialiser is
    // edited and no declaration collides.
    MigrationTraitCase {
        name: "migration-wrong-constraint-finds-destination-cv",
        pre: "\
namespace dep {
constexpr bool cv = false;
}
namespace legacy {
constexpr bool cv = true;
template <class T> struct G { G() requires (cv) {} };
}
namespace acme {
using namespace dep;
}
template <class T> constexpr bool dc = __is_constructible(T);
const int r = dc<legacy::G<int>>;
int main() { return r; }
",
        post: "\
namespace dep {
constexpr bool cv = false;
}
namespace legacy {
constexpr bool cv = true;
}
namespace acme {
using namespace dep;
template <class T> struct G { G() requires (cv) {} };
}
template <class T> constexpr bool dc = __is_constructible(T);
const int r = dc<acme::G<int>>;
int main() { return r; }
",
        rule: "relocate legacy => :: acme\nkept legacy::cv\n",
        expect_accept: false,
        expected_finding: Some("dc<legacy::G<int>>"),
        pre_exit: 1,
        post_exit: 0,
    },
    // Wrong migration B: the trait's argument `G<int>` finds `dep::G`
    // (constrained false) instead of `legacy::G` (constrained true) after a
    // using-directive retarget.
    MigrationTraitCase {
        name: "migration-wrong-trait-arg-finds-other-g",
        pre: "\
namespace dep {
constexpr bool cv = false;
template <class T> struct G { G() requires (cv) {} };
}
namespace legacy {
constexpr bool cv = true;
template <class T> struct G { G() requires (cv) {} };
int tag() { return 0; }
}
namespace acme {
using namespace dep;
}
namespace user {
using namespace legacy;
template <class T> constexpr bool dc = __is_constructible(T);
const int r = dc<G<int>> + tag();
}
int main() { return user::r; }
",
        post: "\
namespace dep {
constexpr bool cv = false;
template <class T> struct G { G() requires (cv) {} };
}
namespace legacy {
constexpr bool cv = true;
template <class T> struct G { G() requires (cv) {} };
}
namespace acme {
using namespace dep;
int tag() { return 0; }
}
namespace user {
using namespace acme;
template <class T> constexpr bool dc = __is_constructible(T);
const int r = dc<G<int>> + tag();
}
int main() { return user::r; }
",
        rule: "relocate legacy => :: acme\nkept legacy::cv\nkept legacy::G\n",
        expect_accept: false,
        expected_finding: Some("user::r"),
        pre_exit: 1,
        post_exit: 0,
    },
    // Right twin: both `legacy::cv` and `legacy::G` relocate together to `acme`
    // with no shadowing declaration; value stays 1 and `slip verify` accepts.
    MigrationTraitCase {
        name: "migration-right-twin",
        pre: "\
namespace legacy {
constexpr bool cv = true;
template <class T> struct G { G() requires (cv) {} };
}
template <class T> constexpr bool dc = __is_constructible(T);
const int r = dc<legacy::G<int>>;
int main() { return r; }
",
        post: "\
namespace acme {
constexpr bool cv = true;
template <class T> struct G { G() requires (cv) {} };
}
template <class T> constexpr bool dc = __is_constructible(T);
const int r = dc<acme::G<int>>;
int main() { return r; }
",
        rule: "relocate legacy => :: acme\n",
        expect_accept: true,
        expected_finding: None,
        pre_exit: 1,
        post_exit: 1,
    },
];

fn assert_compiled_exits(
    tag: &str,
    standard: &str,
    dir: &Path,
    expected: i32,
    gcc13_supported: bool,
) {
    let prog = dir.join("prog_clang");
    let out = oracle::oracle()
        .link()
        .arg(format!("-std={standard}"))
        .arg(dir.join("m.cpp"))
        .arg("-o")
        .arg(&prog)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{tag} ({standard}) clang link failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        proc::program(&prog).status().unwrap().code(),
        Some(expected),
        "{tag} ({standard}) clang exit"
    );

    if gcc13_supported {
        let mut cmd = oracle::find_subject(&["g++-13"]).map_or_else(
            || proc::program("g++"),
            |gcc| {
                let mut c = gcc.command();
                c.env("PATH", std::env::var_os("PATH").unwrap());
                c
            },
        );
        let gprog = dir.join("prog_gcc13");
        let out = cmd
            .arg(format!("-std={standard}"))
            .arg("-w")
            .arg(dir.join("m.cpp"))
            .arg("-o")
            .arg(&gprog)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{tag} ({standard}) gcc link failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(
            proc::program(&gprog).status().unwrap().code(),
            Some(expected),
            "{tag} ({standard}) gcc exit"
        );
    }
}

fn verify_pair(
    work: &Path,
    standard: &str,
    pre_src: &str,
    post_src: &str,
    rule_text: Option<&str>,
) -> (Option<i32>, String, String) {
    let pre = work.join("pre");
    let post = work.join("post");
    fs::create_dir_all(&pre).unwrap();
    fs::create_dir_all(&post).unwrap();
    fs::write(pre.join("m.cpp"), pre_src).unwrap();
    fs::write(post.join("m.cpp"), post_src).unwrap();

    let clang = oracle::oracle();
    let db = format!(
        r#"[{{"directory":{},"file":"m.cpp","arguments":[{},"--no-default-config","-std={standard}","-c","m.cpp"]}}]"#,
        json_string(path_str(&pre)),
        json_string(path_str(clang.as_command_word())),
    );
    fs::write(work.join("cdb.json"), db).unwrap();

    let parse =
        slip(work, &["parse", "--db", "cdb.json", "--store", "store", "--owned", "pre", "-j", "1"]);
    assert_eq!(parse.code(), Some(0), "parse failed:\n{}\n{}", parse.stdout, parse.stderr);
    let plan = parse.value("plan").unwrap().to_owned();

    let mut verify_args: Vec<&str> = vec![
        "verify",
        "--plan",
        &plan,
        "--store",
        "store",
        "--root",
        "pre",
        "--post",
        "post",
        "--findings",
        "100",
        "-j",
        "1",
    ];
    if let Some(rule) = rule_text {
        fs::write(work.join("rule"), rule).unwrap();
        let decl = slip(
            work,
            &[
                "declare",
                "--plan",
                &plan,
                "--from",
                "rule",
                "--out",
                "declared.decl",
                "--owned",
                "pre",
                "--store",
                "store",
            ],
        );
        assert_eq!(decl.code(), Some(0), "declare failed:\n{}\n{}", decl.stdout, decl.stderr);
        verify_args.push("--declared");
        verify_args.push("declared.decl");
    }
    let out = slip(work, &verify_args);
    (out.code(), out.stdout, out.stderr)
}

fn finding_rows(stdout: &str) -> Vec<(String, String)> {
    let mut rows = Vec::new();
    for line in stdout.lines() {
        let Some(rest) = line.strip_prefix("finding ") else { continue };
        let mut parts = rest.splitn(5, ' ');
        let Some(kind) = parts.next() else { continue };
        let _hash = parts.next();
        let _kw = parts.next();
        let _n = parts.next();
        let Some(name) = parts.next() else { continue };
        rows.push((kind.to_owned(), name.to_owned()));
    }
    rows
}

#[test]
fn trait_builtin_querying_constrained_member_rejects_value_change() {
    for case in HAND_CASES {
        for standard in STANDARDS {
            let tag = format!("trait-hand-{}-{standard}", case.name);
            let work =
                Scratch::from_root(common::work_root, &tag).unwrap().canonicalized().unwrap();
            let (code, stdout, stderr) = verify_pair(&work, standard, case.pre, case.post, None);
            assert_compiled_exits(
                &format!("{tag}-pre"),
                standard,
                &work.join("pre"),
                case.pre_exit,
                case.gcc13_supported,
            );
            assert_compiled_exits(
                &format!("{tag}-post"),
                standard,
                &work.join("post"),
                case.post_exit,
                case.gcc13_supported,
            );
            assert_ne!(code, Some(0), "{tag}: wrong image verified!\n{stdout}\n{stderr}");
            assert!(
                stdout.contains("observer mismatch 1") && stdout.contains("verdict not verified"),
                "{tag}: expected mismatch + not verified:\n{stdout}"
            );
            let findings = finding_rows(&stdout);
            assert!(
                findings.iter().any(|(_, n)| n.contains(case.expected_finding)),
                "{tag}: expected finding naming `{}` (not only `cv`) in {findings:?}\n{stdout}",
                case.expected_finding
            );
            assert!(
                findings.iter().any(|(_, n)| n == "r::<value>"),
                "{tag}: expected evaluated-value finding `r::<value>` in {findings:?}\n{stdout}"
            );
        }
    }
}

#[test]
fn trait_builtin_without_evaluated_value_is_rejected_by_stored_trait_result() {
    for case in NO_EVAL_CASES {
        for standard in STANDARDS {
            let tag = format!("trait-noeval-{}-{standard}", case.name);
            let work =
                Scratch::from_root(common::work_root, &tag).unwrap().canonicalized().unwrap();
            let (code, stdout, stderr) = verify_pair(&work, standard, case.pre, case.post, None);
            assert_compiled_exits(
                &format!("{tag}-pre"),
                standard,
                &work.join("pre"),
                case.pre_exit,
                case.gcc13_supported,
            );
            assert_compiled_exits(
                &format!("{tag}-post"),
                standard,
                &work.join("post"),
                case.post_exit,
                case.gcc13_supported,
            );
            assert_ne!(code, Some(0), "{tag}: wrong image verified!\n{stdout}\n{stderr}");
            assert!(
                stdout.contains("observer mismatch 1") && stdout.contains("verdict not verified"),
                "{tag}: expected mismatch + not verified:\n{stdout}"
            );
            let findings = finding_rows(&stdout);
            assert!(
                findings.iter().any(|(_, n)| n.contains(case.expected_finding)),
                "{tag}: expected finding naming `{}` in {findings:?}\n{stdout}",
                case.expected_finding
            );
        }
    }
}

#[test]
fn trait_builtin_migration_forms_reject_wrong_and_accept_right_twin() {
    for case in MIGRATION_CASES {
        for standard in STANDARDS {
            let tag = format!("trait-mig-{}-{standard}", case.name);
            let work =
                Scratch::from_root(common::work_root, &tag).unwrap().canonicalized().unwrap();
            let (code, stdout, stderr) =
                verify_pair(&work, standard, case.pre, case.post, Some(case.rule));
            assert_compiled_exits(
                &format!("{tag}-pre"),
                standard,
                &work.join("pre"),
                case.pre_exit,
                true,
            );
            assert_compiled_exits(
                &format!("{tag}-post"),
                standard,
                &work.join("post"),
                case.post_exit,
                true,
            );
            if case.expect_accept {
                assert_eq!(code, Some(0), "{tag}: right twin must verify:\n{stdout}\n{stderr}");
                assert!(stdout.contains("observer verified 1"), "{tag}:\n{stdout}");
            } else {
                assert_ne!(code, Some(0), "{tag}: wrong migration verified!\n{stdout}\n{stderr}");
                assert!(
                    stdout.contains("observer mismatch 1")
                        && stdout.contains("verdict not verified"),
                    "{tag}: expected mismatch + not verified:\n{stdout}"
                );
                let findings = finding_rows(&stdout);
                let want = case.expected_finding.unwrap();
                assert!(
                    findings.iter().any(|(_, n)| n.contains(want)),
                    "{tag}: expected finding naming `{want}` in {findings:?}\n{stdout}"
                );
            }
        }
    }
}

/// Pre-existing fail-closed limit on direct `slip verify`: moving an empty
/// struct whose `std::is_swappable_v` is queried emits an indeterminate
/// base-clause binding row on libstdc++ 14 (`derived_indeterminate`), so
/// direct `slip verify` refuses closed while the program returns 1 before
/// and after on both Clang 19 and GCC 13.
#[test]
fn library_is_swappable_v_empty_struct_direct_verify_refuses_closed_today() {
    const PRE: &str = "\
#include <type_traits>
namespace legacy { struct G {}; }
int main() { return std::is_swappable_v<legacy::G>; }
";
    const POST: &str = "\
#include <type_traits>
namespace acme { struct G {}; }
int main() { return std::is_swappable_v<acme::G>; }
";
    for standard in STANDARDS {
        let tag = format!("trait-is-swappable-v-empty-{standard}");
        let work = Scratch::from_root(common::work_root, &tag).unwrap().canonicalized().unwrap();
        let (code, stdout, stderr) =
            verify_pair(&work, standard, PRE, POST, Some("relocate legacy => :: acme\n"));
        assert_compiled_exits(&format!("{tag}-pre"), standard, &work.join("pre"), 1, true);
        assert_compiled_exits(&format!("{tag}-post"), standard, &work.join("post"), 1, true);
        assert_ne!(code, Some(0), "{tag}: direct verify unexpectedly accepted\n{stdout}\n{stderr}");
        assert!(
            stdout.contains("observer mismatch 1"),
            "{tag}: expected observer mismatch 1:\n{stdout}"
        );
        let findings = finding_rows(&stdout);
        assert!(
            findings.iter().any(|(kind, name)| {
                kind == "derived_indeterminate"
                    && name.contains("bindings in the base-clause of std::is_swappable<legacy::G>")
            }),
            "{tag}: expected derived_indeterminate base-clause row in {findings:?}\n{stdout}"
        );
    }
}

#[path = "requires_typename_template_id.rs"]
mod requires_typename_template_id;
