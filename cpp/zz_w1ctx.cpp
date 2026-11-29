#include <cstdio>
struct X { int v; constexpr operator int() const { return v; } };
struct A { static constexpr X value{1}; };
struct Bq { static constexpr bool value = true; };
constexpr bool K = true;
template <int N> struct P { static constexpr int v = N; };
#ifdef AFTER
#define KK
#else
#define KK && K
#endif
template <class T> using Sel = P<(T::value KK)>;
template <class T, int N = (T::value KK)> int dt() { return N; }
template <class T> int ne() noexcept(T::value KK) { return 1; }
template <class T> struct D : P<(T::value KK)> {};
template <class T> struct M { char a[(T::value KK) ? 1 : 2]; };
template <class T> int fb() { return P<(T::value KK)>::v; }
constexpr int operator&&(X, bool) { return 42; }
int main() {
  std::printf("alias=%d dta=%d base=%d fb=%d arr=%zu\n", Sel<A>::v, dt<A>(), D<A>::v, fb<A>(), sizeof(M<A>));
}
