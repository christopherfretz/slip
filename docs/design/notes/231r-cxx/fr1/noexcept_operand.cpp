#include "../head.h"
template <class T> struct O { void f() noexcept(sizeof(VT(typename T::X) *) > 0) {} };
bool b = noexcept(O<n::S>{}.f());
