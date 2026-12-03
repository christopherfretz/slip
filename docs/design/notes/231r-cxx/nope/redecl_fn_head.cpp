#include "../head.h"
template <class T, void_t<typename T::Nope> * = nullptr> int rf(T);
template <class T, void_t<typename T::Nope> *> int rf(T) { return 0; }
int u = rf(n::S{});
