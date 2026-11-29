void f(long);
template <class U> void f(U);
#ifdef B
void f(int);
#endif
template <void (*)(int)> struct X { static constexpr bool v = true; };
template <class T> void g(T) requires (sizeof(T) > 0 && X<f>::v);
int u = (g(1), 0);
template <class T> void g(T) requires (sizeof(T) > 0 && X<f>::v) {}
