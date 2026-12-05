#include "head.h"
template <class T> struct FH { template <class U> friend int ff(U, FH, VT(typename T::X) * = nullptr) { return 0; } };
int u = ff(1, FH<n::S>{});
