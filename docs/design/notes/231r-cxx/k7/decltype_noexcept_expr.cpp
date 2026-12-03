#include "../head.h"
template <class T> int f(T) { return noexcept(void_t<typename T::Nope>()) ? 1 : 0; }
int u = f(n::S{});
