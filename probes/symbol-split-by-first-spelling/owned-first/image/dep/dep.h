#pragma once
#include <type_traits>
namespace legacy { namespace md {
namespace detail { template <class V> struct Info { static const int value = 4; }; }
inline int apart() { return 8; }
} }
