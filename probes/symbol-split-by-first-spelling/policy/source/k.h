// `kas` moves. Its return type is the type of `has`, and both units instantiate it.
#pragma once
#include "i.h"
namespace legacy { namespace md {
template <class X> inline std::enable_if_t<detail::Info<X>::value == 4, int> kas(int m) { static int n = 0; return n += m; }
} }
int other();
