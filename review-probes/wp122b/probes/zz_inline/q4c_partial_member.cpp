char f(int);
template<class T, class U> struct P;
template<class T> struct P<T*, int> { template<class V> auto m(V v) -> decltype(f(v)); };
#ifdef B
long f(long);
#endif
template<class T> template<class V> auto P<T*, int>::m(V v) -> decltype(f(v)) { return f(v); }
P<int*, int> p;
int use() { return (int)p.m(1) + (int)p.m(2L); }
template struct P<long*, int>;
