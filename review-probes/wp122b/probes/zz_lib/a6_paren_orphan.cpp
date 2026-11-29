template <class T> void f(T);
template <class T> auto g(T) -> decltype((f<T>));
#ifdef B
template <class T> requires (sizeof(T) == 8) long f(T);
#endif
int u = sizeof(&g(1));
template <class T> auto g(T) -> decltype((f<T>)) { return f<T>; }
