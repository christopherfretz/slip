char f(int);
#define TWICE(e) sizeof(e) + sizeof(e)
template<class T> auto g(T t) -> char(*)[TWICE(f(t))];
#ifdef B
long f(long);
#endif
template<class T> auto g(T t) -> char(*)[TWICE(f(t))] { return nullptr; }
