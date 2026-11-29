char f(int);
template<class T> struct S { template<class U> static const int v; };
#ifdef B
long f(long);
#endif
template<class T> template<class U> const int S<T>::v = sizeof(f(U()));
int use() { return S<int>::v<long>; }
