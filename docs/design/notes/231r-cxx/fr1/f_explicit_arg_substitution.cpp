#include "../head.h"
template <class T> constexpr VT(typename T::X) *g(int) { return nullptr; }
template <class T> constexpr int g(...) { return 2; }
auto u = g<n::S>(0);
