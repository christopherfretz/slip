#include "../head.h"
#define MX(a) a
template <class T, class = void, class = void> struct PS { static constexpr int v = 0; };
template <class T> struct PS<T, void_t<MX(typename T::X)>, void_t<MX(typename T::X)>> { static constexpr int v = 0; };
int u = PS<n::S>::v;
