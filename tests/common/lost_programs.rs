//! Programs whose migration needs the evidence of its verify workers.

/// Both readers refuse the first image, and each cures the shared macro.
pub const MACRO: [(&str, &str); 4] = [
    (
        "m.cpp",
        "#include \"defs.h\"
namespace legacy { inline int* h(){ return nullptr; } }
namespace legacy { template<class T> int* k(T){ return nullptr; } }
namespace sub { namespace acme { struct Z; int k(Z); int k(Z, Z); }
#include \"shared.h\"
}
int other(); int main(){ return sub::use() * 10 + 1 + other(); }\n",
    ),
    (
        "b.cpp",
        "#include \"defs.h\"
namespace legacy { inline int* h(){ return nullptr; } }
namespace legacy { template<class T> int* k(T){ return nullptr; } }
namespace sub { namespace acme { int h(); int k(int); }
#include \"shared.h\"
}
int other(){ return 1 + sub::use(); }\n",
    ),
    (
        "defs.h",
        "namespace legacy { struct Arg { int v; }; \
         template<class T> int f(T*, Arg* a = nullptr){ return a ? a->v : 5; } }\n",
    ),
    (
        "shared.h",
        "#define FUN(n) ::legacy::n
static int use(){ auto a = FUN(f)(legacy::h()); return FUN(f)(legacy::k(a)); }\n",
    ),
];

/// The first image names a type and a second `pick`. The judge has to see
/// where, or the plan keeps both names.
pub const JUDGE: [(&str, &str); 2] = [
    (
        "m.cpp",
        "namespace legacy::detail {
template<class T> int pick(T t) { return int(t); }
int pick(int t) { return t; }
}
namespace first {
struct acme {};
template<class T> int call(T t) { return legacy::detail::pick(t); }
}
namespace second {
namespace acme::detail { inline int pick(int t) { return t + 1; } }
template<class T> int call(T t) { return legacy::detail::pick(t); }
}
int main() { return first::call(21) + second::call(21) - 42; }\n",
    ),
    (
        "other.cpp",
        "namespace legacy::support {
inline int g() { return 1; }
}
template<class T> constexpr bool empty_v() { return __is_empty(T); }
template<class T> struct is_empty { static constexpr bool value = empty_v<T>(); };
template<class H, bool = is_empty<H>::value> struct Head { H head; };
struct X { int n; };
int use() { Head<X> h{{1}}; return h.head.n + legacy::support::g(); }\n",
    ),
];

/// The program of `wp250_unparsable_reader_is_frozen_and_the_rest_publishes`.
/// The gate is the first to see that `main.cpp` does not parse in the image:
/// no edit can reach the name in the read-only `use.h`.
pub const GATE: [(&str, &str); 6] = [
    (
        "dep/ro.h",
        "#pragma once
namespace legacy {
template <class T> struct Expected { T value; };
namespace remarks { struct P { int v; }; Expected<P> make(); }
}\n",
    ),
    ("dep/use.h", "#pragma once\ninline int use_it() { return remarks::moved_remark(); }\n"),
    (
        "api.h",
        "#pragma once
namespace legacy { namespace remarks { inline int moved_remark() { return 4; } } }\n",
    ),
    (
        "tools.h",
        "#pragma once\nnamespace legacy { namespace tools { inline int tool() { return 2; } } }\n",
    ),
    (
        "main.cpp",
        "#include \"dep/ro.h\"
#include \"api.h\"
using namespace legacy;
using namespace legacy::remarks;
#include \"dep/use.h\"
Expected<P> remarks::make() { return Expected<P>{P{3}}; }
int main() { return (::legacy::remarks::make().value.v == 3 && use_it() == 4) ? 0 : 1; }\n",
    ),
    (
        "other.cpp",
        "#include \"api.h\"
#include \"tools.h\"
int z() { return legacy::tools::tool() + legacy::remarks::moved_remark(); }\n",
    ),
];
