#pragma once
#include "dep.h"
namespace legacy { namespace md {
template <class X> inline std::enable_if_t<detail::Info<X>::value == 4, int> kas(int m) { static int n = 0; return n += m; }
} }
int other();
