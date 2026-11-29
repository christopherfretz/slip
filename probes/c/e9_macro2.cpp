template <class T> void f(T);
#define TWO(n) template <class T> auto n##1(T) -> decltype(f<T>)*; template <class T> auto n##2(T) -> decltype(f<T>)*;
TWO(g)
#ifdef B
template <class T> requires (sizeof(T) == 8) long f(T);
#endif
int u = sizeof(g1(1)) + sizeof(g2(1));
template <class T> auto g1(T) -> decltype(f<T>)* { return nullptr; }
template <class T> auto g2(T) -> decltype(f<T>)* { return nullptr; }
