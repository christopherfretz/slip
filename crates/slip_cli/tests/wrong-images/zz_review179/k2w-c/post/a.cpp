#include <type_traits>
#include <utility>
namespace n {
struct Any { template <class T> Any(const T &) {} };
int tag(Any);
} // namespace n
namespace b {
struct M { int v; };
} // namespace b
template <class T, class = void> struct has_tag : std::false_type {};
template <class T>
struct has_tag<T, std::void_t<decltype(tag(std::declval<const T &>()))>> : std::true_type {};
template <class T> constexpr bool has_tag_v = has_tag<T>::value;
int f(const b::M &) { return has_tag_v<b::M> ? 1 : 2; }
