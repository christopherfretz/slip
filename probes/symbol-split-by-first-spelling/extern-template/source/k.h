// `kas` moves. Its return type is the type of `has`; b.cpp instantiates it.
#pragma once
#include "i.h"
namespace legacy { namespace md {
template <class X> std::enable_if_t<detail::Info<X>::value == 4, int> kas(int m);
extern template std::enable_if_t<detail::Info<int>::value == 4, int> kas<int>(int);
} }
