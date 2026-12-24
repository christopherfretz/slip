#pragma once
#include "dep/dep.h"
namespace acme { namespace md {
template <class X> inline int has(int m) { using R = std::enable_if_t<::legacy::md::detail::Info<X>::value == 4, int>; return R(1) + m; }
} }
