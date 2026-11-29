char f(int);
#ifdef B
long f(long);
#endif
#define TWO(n) template <class T> int n##1(T t) { return sizeof(f(t)); } template <class T> int n##2(T t) { return sizeof(f(t)); }
TWO(g)
int use() { return g1(1L) + g2(1L); }
