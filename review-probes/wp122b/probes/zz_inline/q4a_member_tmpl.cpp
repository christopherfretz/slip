char f(int);
template<class T> struct S { template<class U> static auto m(U u) -> decltype(f(u)); };
#ifdef B
long f(long);
#endif
template<class T> template<class U> auto S<T>::m(U u) -> decltype(f(u)) { return f(u); }
int use() { return (int)S<int>::m(1) + (int)S<int>::m(2L); }
template struct S<long>;
extern template struct S<char>;
int use2() { return (int)S<char>::m(1); }
