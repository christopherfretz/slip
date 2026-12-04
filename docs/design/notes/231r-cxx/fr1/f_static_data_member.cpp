#include "../head.h"
template <class T> struct O { static const int v; };
template <class T> const int O<T>::v = sizeof(VT(typename T::X) *);
int u = O<n::S>::v;
