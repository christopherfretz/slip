#pragma once
#include "dep/dep.h"
namespace legacy { namespace md {
template <class X> inline int has(int m) { using R = std::enable_if_t<detail::Info<X>::value == 4, int>; return R(1) + m; }
} }
