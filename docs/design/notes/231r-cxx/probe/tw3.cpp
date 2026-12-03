#include "../head.h"
template <class T, class = void> struct PS { static constexpr int v = 0; };
template <class T> struct PS<T, void_t<typename T::X>> { typename T::X m; static constexpr int v = 0; };
int u = PS<n::S>::v;
