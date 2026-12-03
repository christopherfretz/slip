#include "../head.h"
template <class T> int f(T) { auto l = [](void_t<typename T::Nope> *p = nullptr) { return 0; }; return l(); }
int u = f(n::S{});
