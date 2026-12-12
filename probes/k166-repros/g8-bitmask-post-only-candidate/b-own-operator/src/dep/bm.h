#pragma once
#include <type_traits>
namespace legacy {
template <class E, class = void> struct is_bitmask_enum : std::false_type {};
template <class E> struct is_bitmask_enum<E, std::enable_if_t<sizeof(E::LLVM_BITMASK_LARGEST_ENUMERATOR) >= 0>> : std::true_type {};
namespace BitmaskEnumDetail {
template <class E, class = std::enable_if_t<is_bitmask_enum<E>::value>>
constexpr E operator|(E a, E b) { return E(unsigned(a) | unsigned(b)); }
}
using BitmaskEnumDetail::operator|;
}
