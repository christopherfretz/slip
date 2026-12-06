#include "dep/a.h"
namespace tt {
template<bool B, class T = void> struct enable_if {};
template<class T> struct enable_if<true, T> { using type = T; };
template<class...> using void_t = void;
template<class T> T&& declval();
}
template<class T, class = void> struct has_probe { static constexpr int v = 1; };
template<class T> struct has_probe<T, tt::void_t<decltype(probe(tt::declval<T>()))>> { static constexpr int v = 2; };
template<class T, class = void> struct K { static constexpr int v = 1; };
template<class T> struct K<T, typename tt::enable_if<legacy::is_good<T>::value>::type> { static constexpr int v = 2; };
namespace legacy { struct X {}; template<> struct is_good<X> { static constexpr bool value = true; }; int use() { return K<X>::v; } }
int main() { return legacy::use(); }
