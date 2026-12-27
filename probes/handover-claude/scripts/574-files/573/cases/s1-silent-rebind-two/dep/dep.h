#pragma once
namespace legacy {
struct B { static constexpr int k() { return 4; } int m() { return 3; } };
struct S : B {};
enum class RE { r1 = 4 };
namespace detail { inline constexpr int inner = 4; }
template <int N> struct DQ { static constexpr int v = N; };
template <int N> int dt() { return N; }
template <int N> int dv = N;
template <class T> struct DG { DG(T, int) {} DG(T *) {} };
}
#define DEPK() B::k()
#define DEPNS() detail
#define DEPE() RE
#define DEPU() detail::inner
#define DEPS() S
namespace acme { struct B { static constexpr int k() { return 4; } }; }
