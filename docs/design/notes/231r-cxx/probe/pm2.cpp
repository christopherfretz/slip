#include "../head.h"
#define TX(T) typename T::X
template <class T, class = void, class = void> struct PS { static constexpr int v = 0; };
template <class T> struct PS<T, void_t<TX(T)>, void_t<TX(T) *>> { static constexpr int v = 0; };
int u = PS<n::S>::v;
