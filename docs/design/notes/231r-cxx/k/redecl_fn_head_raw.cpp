#include "../head.h"
template <class T, typename T::X * = nullptr> int rf(T);
template <class T, typename T::X *> int rf(T) { return 0; }
int u = rf(n::S{});
