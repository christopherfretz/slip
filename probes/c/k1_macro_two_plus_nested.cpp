template <class T> void f(T);
namespace ns {
#define INNER(n) template <class T> auto n(T) -> decltype(f<T>)*;
#define OUTER template <class T> auto g1(T) -> decltype(f<T>)*; template <class T> auto g2(T) -> decltype(f<T>)*; INNER(g3)
OUTER
}
#ifdef B
template <class T> requires (sizeof(T) == 8) long f(T);
#endif
namespace ns {
int u = sizeof(g1(1)) + sizeof(g2(1)) + sizeof(g3(1));
template <class T> auto g1(T) -> decltype(f<T>)* { return nullptr; }
template <class T> auto g2(T) -> decltype(f<T>)* { return nullptr; }
template <class T> auto g3(T) -> decltype(f<T>)* { return nullptr; }
}
