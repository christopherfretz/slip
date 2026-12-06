namespace tt {
template<bool B, class T = void> struct enable_if {};
template<class T> struct enable_if<true, T> { using type = T; };
template<class...> using void_t = void;
template<class T> T&& declval();
}
template<class T, class = void> struct has_probe { static constexpr int v = 1; };
template<class T> struct has_probe<T, tt::void_t<decltype(probe(tt::declval<T>()))>> { static constexpr int v = 2; };
struct Tag { static constexpr bool big = false; };
template<class T, class = void> struct K { static constexpr int v = 1; };
template<class T> struct K<T, typename tt::enable_if<T::big>::type> { static constexpr int v = 2; };
namespace legacy { struct Tag { static constexpr bool big = true; }; }
namespace acme { int use() { return K<Tag>::v; } }
int main() { return acme::use(); }
