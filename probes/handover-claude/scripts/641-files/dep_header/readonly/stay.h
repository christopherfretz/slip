#if __has_include(<cstddef>)
#include <cstddef>
#endif
#include <type_traits>
namespace llvm { template <class E> struct is_mask : std::false_type {};
template <class E, class = std::enable_if_t<is_mask<E>::value>> constexpr int operator|(E, E) { return 50; } }
