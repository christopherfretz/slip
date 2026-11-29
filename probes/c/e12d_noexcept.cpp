void f(long);
template <class U> void f(U);
#ifdef B
void f(int);
#endif
template <void (*)(int)> struct X { static constexpr bool v = true; };
template <class T> void g(T) noexcept(X<f>::v && sizeof(T) > 0);
bool u = noexcept(g(1));
template <class T> void g(T) noexcept(X<f>::v && sizeof(T) > 0) {}
