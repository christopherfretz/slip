namespace kit {
template <class T, T v> struct constant { static constexpr T value = v; };
template <class T> constexpr bool empty_v() { return __is_empty(T); }
template <class T> struct is_empty { static constexpr bool value = empty_v<T>(); };
template <unsigned I, class H, bool = is_empty<H>::value> struct Head_base { H head; };
template <class A, class B> struct tuple : Head_base<0, A>, Head_base<1, B> {
  tuple(A a, B b) : Head_base<0, A>{a}, Head_base<1, B>{b} {}
  A &first() { return static_cast<Head_base<0, A> &>(*this).head; }
  B &second() { return static_cast<Head_base<1, B> &>(*this).head; }
};
}
namespace acme { inline int unrelated() { return 0; } }
namespace acme::v2 {
struct X { int v; };
template <class T> int f(T, long) { return 2; }
int g(X x) { kit::tuple<X, long> t{x, 4}; return f(x, 0L) + t.second() - 2 + t.first().v; }
}
int main() { return acme::v2::g(acme::v2::X{3}); }
namespace other {
struct Y {};
constexpr int make(Y *) { return 4; }
template <class T> struct CB { char a[([] { return make((T *)0); }())]; };
CB<Y> cb;
}
