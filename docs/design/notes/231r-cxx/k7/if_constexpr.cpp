#include "../head.h"
template <class T> int f(T) { if constexpr (sizeof(void_t<typename T::Nope> *) > 0) return 1; return 0; }
int u = f(n::S{});
