char f(int);
template<class T> auto g(T t) -> decltype((f)(t));
#ifdef B
long f(long);
#endif
template<class T> auto g(T t) -> decltype((f)(t)) { return (f)(t); }
int use() { return 0; }
