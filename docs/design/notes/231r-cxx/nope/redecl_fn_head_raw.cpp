#include "../head.h"
template <class T, typename T::Nope * = nullptr> int rf(T);
template <class T, typename T::Nope *> int rf(T) { return 0; }
int u = rf(n::S{});
