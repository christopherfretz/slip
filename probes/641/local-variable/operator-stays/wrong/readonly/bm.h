#include <type_traits>
#include <utility>
#include <vector>
namespace llvm { template <typename E, typename Enable = void> struct is_bitmask_enum : std::false_type { };
template <typename E> struct is_bitmask_enum<E, std::enable_if_t<sizeof(E::LLVM_BITMASK_LARGEST_ENUMERATOR) >= 0>> : std::true_type { };
namespace BitmaskEnumDetail { template <typename E, typename = std::enable_if_t<is_bitmask_enum<E>::value>> constexpr E operator|(E L, E R) { return static_cast<E>(50); } }
using BitmaskEnumDetail::operator|; }
namespace llvm { template <class A, class B, class = std::enable_if_t<std::is_enum_v<A> && std::is_enum_v<B>>> constexpr int operator|(A, B) { return 50; } }
