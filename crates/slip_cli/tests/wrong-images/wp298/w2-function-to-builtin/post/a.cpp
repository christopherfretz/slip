namespace kit {
template <bool, class T = void> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <class E> struct is_mask { static constexpr bool value = false; };
}
namespace outer {
template <class E, class = typename kit::enable_if<kit::is_mask<E>::value>::type> E operator~(E);
}
namespace acme { enum F { A = 1 }; }
namespace outer {
inline int operator~(acme::F) { return 7; }
}
namespace acme { int f() { return ~A; } }
int main() { return acme::f() & 0xff; }
