#include "../head.h"
template <class T, void_t<typename T::X> *P = nullptr> int rf(T) { return 0; }
int u = rf(n::S{});
