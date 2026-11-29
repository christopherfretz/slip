char f(int);
#ifdef B
long f(long);
#endif
template <class T, int N = sizeof(f(T()))> int g(T);
int u = g(1L);
template <class T, int N> int g(T) { return N; }
int use() { return g(2L); }
