char f(int);
#ifdef B
long f(long);
#endif
template <class T> int g(T, int = sizeof(f(T())));
int u = g(1L);
template <class T> int g(T, int n) { return n; }
int use() { return g(2L); }
