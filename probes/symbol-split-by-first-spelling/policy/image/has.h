// `has` stays by the policy; the name in its return type is written anew.
#pragma once
#include "i.h"
namespace legacy { namespace md {
template <class X> inline std::enable_if_t<::acme::md::detail::Info<X>::value == 4, int> has(int m) { return 1 + m; }
} }
