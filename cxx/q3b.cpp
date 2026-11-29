#include <cstdio>
struct A { constexpr A() {} };
constexpr A operator&&(A, A) { return A{}; }
constexpr bool operator&&(A, bool) { return true; }
template <class... T> struct V { static constexpr A a{}; };
template <class T> struct V1 { static constexpr A a{}; };
#if CASE == 1
template <class... T> requires ((V1<T>::a && ... && true)) int h(T...) { return 1; }
#elif CASE == 2
template <class... T> requires (V1<T>::a && ...) int h(T...) { return 1; }
#endif
int main() { printf("%d\n", h(1, 2)); }
