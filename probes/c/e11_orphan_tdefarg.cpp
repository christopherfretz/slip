template <class T> void f(T);
template <class T, auto P = &f<T>> int g(T);
#ifdef B
template <class T> requires (sizeof(T) == 8) long f(T);
#endif
int u = g(1);
template <class T, auto P> int g(T) { return 0; }
