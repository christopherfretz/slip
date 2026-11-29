template <class U> void f(U);
#ifdef B
void f(int);
#endif
template <void (*p)(int)> struct X { static constexpr bool v = (p == &f<int>); };
template <class T> requires (X<f>::v) int h(T);
#ifndef B
void f(int);
#endif
template <class T> char h(T);
#ifdef B
static_assert(sizeof(h(1)) == 1);
#else
static_assert(sizeof(h(1)) == 4);
#endif
int u = sizeof(h(1));
template <class T> requires (X<f>::v) int h(T) { return 0; }
