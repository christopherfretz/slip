struct P1 { int a, b; };
struct P2 { long a, b; };
P1 h(int);
#ifdef B
P2 h(long);
#endif
template <class T> int g(T t) { auto [a, b] = h(t); return sizeof(a); }
int use() { return g(1L); }
