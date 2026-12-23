#include <type_traits>
#include <utility>
#include <vector>
namespace mason { namespace json { struct Value { int k; template <class T, class = std::enable_if_t<std::is_integral_v<T> && std::is_unsigned_v<T> && sizeof(T) == 8>, bool = false> Value(T) : k(1) { } };
inline bool operator==(const Value &, const Value &) { return true; } inline bool operator!=(const Value &, const Value &) { return false; } using It = std::vector<std::pair<const char *, const char *>>::iterator; inline bool operator!=(const It &, const It &) { return false; } } }
