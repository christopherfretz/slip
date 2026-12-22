#pragma once
#include <type_traits>
#include <cstdint>
#include "ostream.h"
namespace llvm {
namespace json {
template <typename T>
constexpr bool is_uint_64_bit_v =
    std::is_integral_v<T> && std::is_unsigned_v<T> && sizeof(T) == sizeof(uint64_t);
class Value {
public:
  template <typename T, typename = std::enable_if_t<std::is_same_v<T, bool>>, bool = false>
  Value(T B) {}
  template <typename T, typename = std::enable_if_t<is_uint_64_bit_v<T>>>
  Value(T V) {}
  template <typename T, typename = std::enable_if_t<std::is_integral_v<T>>,
            typename = std::enable_if_t<!std::is_same_v<T, bool>>,
            typename = std::enable_if_t<!is_uint_64_bit_v<T>>>
  Value(T I) {}
};
inline raw_ostream &operator<<(raw_ostream &OS, const Value &) { return OS; }
} // namespace json
} // namespace llvm
