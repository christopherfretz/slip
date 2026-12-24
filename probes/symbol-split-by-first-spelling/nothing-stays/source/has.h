// Control: `has` moves too, and no name in a return type is written anew.
#pragma once
#include "i.h"
namespace legacy { namespace md {
template <class X> inline std::enable_if_t<detail::Info<X>::value == 4, int> has(int m) { return 1 + m; }
} }
