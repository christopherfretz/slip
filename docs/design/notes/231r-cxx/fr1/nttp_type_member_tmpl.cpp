#include "../head.h"
struct H { template <class T, VT(typename T::X) *P = nullptr> int g(T) { return 0; } };
int u = H{}.g(n::S{});
