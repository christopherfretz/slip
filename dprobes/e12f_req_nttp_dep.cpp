void f(long);
template <class U> void f(U);
#ifdef B
void f(int);
#endif
template <void (*)(int), class T> struct X { static constexpr bool v = sizeof(T) > 0; };
template <class T> requires (X<f, T>::v) void g(T);
int u = (g(1), 0);
template <class T> requires (X<f, T>::v) void g(T) {}
