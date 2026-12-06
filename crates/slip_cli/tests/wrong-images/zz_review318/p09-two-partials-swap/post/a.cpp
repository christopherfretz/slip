#include "dep/a.h"
namespace tt {
template<bool B, class T = void> struct enable_if {};
template<class T> struct enable_if<true, T> { using type = T; };
template<class...> using void_t = void;
template<class T> T&& declval();
}
template<class T, class = void> struct has_probe { static constexpr int v = 1; };
template<class T> struct has_probe<T, tt::void_t<decltype(probe(tt::declval<T>()))>> { static constexpr int v = 2; };
template<class T, class = void> struct Q { static constexpr int v = 0; };
template<class T> struct Q<T, decltype(void(p1(tt::declval<T>())))> { static constexpr int v = 1; };
template<class T> struct Q<T, decltype(void(p2(tt::declval<T>())))> { static constexpr int v = 2; };
namespace acme { struct X {}; }
namespace legacy { void p1(acme::X); }
namespace acme { int use() { return Q<X>::v; } }
int main() { return acme::use(); }
