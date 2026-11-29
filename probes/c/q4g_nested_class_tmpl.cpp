char f(int);
template<class T> struct O { template<class U> struct I; template<class U> static auto g(U u) -> decltype(f(u)); };
#ifdef B
long f(long);
#endif
template<class T> template<class U> struct O<T>::I { decltype(f(U())) x; };
template<class T> template<class U> auto O<T>::g(U u) -> decltype(f(u)) { return f(u); }
O<int>::I<long> x;
template<> template<class U> auto O<char>::g(U u) -> decltype(f(u)) { return f(u); }
int use() { return (int)O<int>::g(1) + (int)O<char>::g(1); }
