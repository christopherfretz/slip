#include "../head.h"
template <class T, class = void> struct PS { static constexpr int v = 0; };
template <class T> struct PS<T, void_t<typename T::Nope>> { static constexpr int v = 0; };
template <class U> int f() { return PS<U>::v; }
int u = f<n::S>();
