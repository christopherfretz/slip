// `has` stays because a read-only macro writes `Thing` in it.
#pragma once
#include "i.h"
namespace legacy { namespace md {
template <class X> inline std::enable_if_t<detail::Info<X>::value == 4, int> has(int m) { return THING()().n + m; }
} }
