namespace kit {
template <bool B, class T = void> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <bool B, class T = void> using enable_if_t = typename enable_if<B, T>::type;
template <class T> T &&declval();
template <class...> using void_t = void;
struct false_type { static constexpr bool value = false; };
struct true_type { static constexpr bool value = true; };
}
namespace legacy {
template <class, template <class...> class Op, class... Args> struct detector { using value_t = kit::false_type; };
template <template <class...> class Op, class... Args> struct detector<kit::void_t<Op<Args...>>, Op, Args...> { using value_t = kit::true_type; };
template <template <class...> class Op, class... Args> using is_detected = typename detector<void, Op, Args...>::value_t;
template <class T> using HasF = decltype(kit::declval<T>().f());
}
namespace acme {
template <class T> kit::enable_if_t<::legacy::is_detected<::legacy::HasF, T>::value, int> h(const T &) { return 1; }
}
namespace legacy {
inline int h(int) { return 2; }
inline int use() { return h(3); }
}
int main() { return legacy::use(); }
