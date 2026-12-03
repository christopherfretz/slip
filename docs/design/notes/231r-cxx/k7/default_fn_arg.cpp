#include "../head.h"
template <class T> int f(T, int = sizeof(void_t<typename T::Nope> *)) { return 0; }
int u = f(n::S{});
