char f(int);
template<class T> struct A { template<class U> friend auto q(A, U u) -> decltype(f(u)) { return f(u); } };
#ifdef B
long f(long);
#endif
A<int> a;
int use() { return (int)q(a, 1) + (int)q(a, 2L); }
