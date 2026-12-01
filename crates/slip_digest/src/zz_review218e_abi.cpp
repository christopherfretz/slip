#if V == 1
void f() __attribute__((abi_tag));
#elif V == 2
template <class T> void g() __attribute__((abi_tag));
#elif V == 3
struct __attribute__((abi_tag)) S {};
#elif V == 4
enum __attribute__((abi_tag)) E { e };
#elif V == 5
auto l = []() __attribute__((abi_tag)) { return 1; };
#elif V == 6
int x __attribute__((abi_tag));
#elif V == 7
struct F { friend void h() __attribute__((abi_tag)); };
#elif V == 8
template <class T> struct __attribute__((abi_tag)) TS {};
#elif V == 9
void p(int a __attribute__((abi_tag)));
#elif V == 10
struct M { void m() __attribute__((abi_tag)); };
#elif V == 11
template <class T> struct C { void m() __attribute__((abi_tag)); };
#elif V == 12
template <class T> struct C2 { struct __attribute__((abi_tag)) In {}; };
C2<int>::In i12;
#elif V == 13
[[gnu::abi_tag]] void f13();
#elif V == 14
typedef int T14 __attribute__((abi_tag));
#elif V == 15
namespace v15 __attribute__((abi_tag)) {}
#elif V == 16
inline namespace __attribute__((abi_tag)) {}
#elif V == 17
inline namespace v17 {} namespace v17 __attribute__((abi_tag)) { struct S {}; } S g17();
#elif V == 18
inline namespace v18 __attribute__((abi_tag, abi_tag("x"))) { struct S {}; } S g18();
#elif V == 19
inline namespace [[gnu::abi_tag]] v19 { struct S {}; } S g19();
#elif V == 20
template <class T> auto lam = []() __attribute__((abi_tag)) { return T{}; };
#endif
