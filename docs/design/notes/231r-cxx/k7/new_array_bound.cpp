#include "../head.h"
template <class T> int *f(T) { return new int[sizeof(void_t<typename T::Nope> *)]; }
int *u = f(n::S{});
