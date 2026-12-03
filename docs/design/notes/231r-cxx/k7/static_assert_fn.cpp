#include "../head.h"
template <class T> int f(T) { static_assert(sizeof(void_t<typename T::Nope> *) > 0); return 0; }
int u = f(n::S{});
