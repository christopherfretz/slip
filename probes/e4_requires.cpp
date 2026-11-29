template <class T> void f(T);
template <class T> requires (sizeof(&f<T>) > 0) void g(T);
#ifdef B
template <class T> requires (sizeof(T) == 8) long f(T);
#endif
int u = (g(1), 0);
template <class T> requires (sizeof(&f<T>) > 0) void g(T) {}
