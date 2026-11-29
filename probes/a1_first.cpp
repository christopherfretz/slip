char f(int);
template<class T> auto g(T t) -> decltype(f(t));
#ifdef B
long f(long);
#endif
template<class T> auto g(T t) -> decltype(f(t)) { return f(t); }
int use() { return (int)g(1) + (int)g(2L); }
