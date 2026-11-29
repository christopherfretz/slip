#include <cstdio>
struct A { constexpr A() {} };
struct B { constexpr B() {} };
constexpr bool operator&&(A, B) { return true; }
template <class T> concept C1 = true;
template <class T> concept C2 = true;
#if CASE == 1
// parenthesised: atomic? or normalised to conjunction?
template <class T> requires (A{} && B{}) void h(T) {}
#elif CASE == 2
// unparenthesised: grammar
template <class T> requires A{} && B{} void h(T) {}
#elif CASE == 3
// concept definition spine with class operands
template <class T> concept C3 = A{} && B{};
template <class T> requires C3<T> void h(T) {}
#elif CASE == 4
// parenthesised spine of dependent class values
template <class T> struct V { static constexpr A a{}; static constexpr B b{}; };
template <class T> requires (V<T>::a && V<T>::b) void h(T) {}
#elif CASE == 5
// unparenthesised spine of dependent class values
template <class T> struct V { static constexpr A a{}; static constexpr B b{}; };
template <class T> requires V<T>::a && V<T>::b void h(T) {}
#elif CASE == 6
// atomic: comparison wrapping the conjunction calls the user operator&&
template <class T> struct V { static constexpr A a{}; static constexpr B b{}; };
template <class T> requires ((V<T>::a && V<T>::b) == true) void h(T) {}
#elif CASE == 7
// fold of class values
template <class... T> struct V { static constexpr A a{}; };
template <class... T> requires ((V<T>::a && ...)) void h(T...) {}
#elif CASE == 8
template <class T> struct K { void m() requires C1<T> && C2<T> {} };
void h(int) { K<int>{}.m(); }
#endif
int main() { h(1); puts("ok"); }
