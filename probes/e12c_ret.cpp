void f(long);
template <class U> void f(U);
#ifdef B
void f(int);
#endif
template <void (*)(int)> struct X { static constexpr bool v = true; };
template <class T> auto g(T t) -> decltype(X<f>{}, t);
int u = sizeof(g(1));
template <class T> auto g(T t) -> decltype(X<f>{}, t) { return t; }
