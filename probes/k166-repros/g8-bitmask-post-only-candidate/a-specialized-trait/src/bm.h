#pragma once
#include <type_traits>
namespace legacy {
template <class E> struct is_bitmask_enum : std::false_type {};
namespace BitmaskEnumDetail {
template <class E, class = std::enable_if_t<is_bitmask_enum<E>::value>>
constexpr E operator|(E a, E b) { return E(unsigned(a) | unsigned(b)); }
}
using BitmaskEnumDetail::operator|;
namespace sys { namespace fs { enum class perms : unsigned { r = 1, w = 2 }; } }
template <> struct is_bitmask_enum<sys::fs::perms> : std::true_type {};
}
