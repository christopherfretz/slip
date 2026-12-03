#include "../head.h"
template <class T> constexpr int f(T, VT(typename T::X) * = nullptr) { return 1; }
constexpr int f(...) { return 2; }
int u = f(n::S{});
