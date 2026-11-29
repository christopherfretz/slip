template <class T> void f(T);
template <class T> void g(T) noexcept(sizeof(&f<T>) > 0);
#ifdef B
template <class T> requires (sizeof(T) == 8) long f(T);
#endif
bool u = noexcept(g(1));
template <class T> void g(T) noexcept(sizeof(&f<T>) > 0) {}
