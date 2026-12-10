namespace kit {
template <class T, T v> struct constant { static constexpr T value = v; };
template <class T> constexpr bool empty_v() { return __is_empty(T); }
template <class T> struct is_empty { static constexpr bool value = empty_v<T>(); };
template <unsigned I, class H, bool = is_empty<H>::value> struct Head_base { H head; };
template <class...> using void_t = void;
template <class A, class B> struct tuple : Head_base<0, A>, Head_base<1, B> {
  tuple(A a, B b) : Head_base<0, A>{a}, Head_base<1, B>{b} {}
  A &first() { return static_cast<Head_base<0, A> &>(*this).head; }
  B &second() { return static_cast<Head_base<1, B> &>(*this).head; }
};
}
namespace acme { template <class U> int probe(U *) { return 7; } }
namespace acme::v2 {
struct S { int v; };
template <class T, class = void> struct has_probe : kit::constant<bool, false> {};
template <class T> struct has_probe<T, kit::void_t<decltype(probe((T *)0))>> : kit::constant<bool, true> {};
template <class T> int call() {
  kit::tuple<T, long> t{T{3}, 4};
  if constexpr (has_probe<T>::value) return 100; else return t.second() - 2 + t.first().v;
}
}
int main() { return acme::v2::call<acme::v2::S>(); }
