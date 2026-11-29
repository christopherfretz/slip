char f(int);
template<class U> auto q(U u) -> decltype(f(u));
template<class T> struct A { template<class U> friend auto q(U u) -> decltype(f(u)); };
#ifdef B
long f(long);
#endif
template<class U> auto q(U u) -> decltype(f(u)) { return f(u); }
A<int> a; A<long> b;
int use() { return (int)q(1) + (int)q(2L); }
