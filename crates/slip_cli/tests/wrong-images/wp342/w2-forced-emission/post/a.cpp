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
extern "C" int puts(const char *);
inline int note() { puts("registered"); return 1; }
template <class T> struct Reg { static int r; };
template <class T> int Reg<T>::r = note();
namespace acme { template <class U> auto s(U *) { return (void)&Reg<U>::r, 1; } }
int s(...);
namespace acme::v2 {
struct S { int v; };
template <class T, int = sizeof(s((T *)0))> int call() { kit::tuple<T, long> t{T{3}, 4}; return t.second() - 2 + t.first().v; }
}
int main() { return acme::v2::call<acme::v2::S>(); }
