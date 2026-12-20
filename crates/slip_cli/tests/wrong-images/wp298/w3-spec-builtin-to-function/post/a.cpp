namespace kit {
template <bool, class T = void> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <class E> struct is_mask { static constexpr bool value = false; };
}
namespace lib { template <class T> int g(T t) { return ~t; } }
namespace outer { inline int stays() { return 0; } }
namespace acme { enum F { A = 1 }; }
namespace acme {
template <class E, class = typename kit::enable_if<kit::is_mask<E>::value>::type> E operator~(E);
inline int operator~(F) { return 7; }
}
namespace acme { int use() { return lib::g(A); } }
int main() { return acme::use() & 0xff; }
