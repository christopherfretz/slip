char f(int);
#ifdef B
long f(long);
#endif
template <class T> int g(T, int = [](auto x) { return (int)sizeof(f(x)); }(T()));
int u = g(1L);
template <class T> int g(T, int n) { return n; }
