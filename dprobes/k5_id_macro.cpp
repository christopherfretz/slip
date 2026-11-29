template <class T> void f(T);
namespace ns {
#define ID(x) x
ID(template <class T> auto g1(T) -> decltype(f<T>)*;) ID(template <class T> auto g2(T) -> ID(decltype(f<T>))*;)
}
#ifdef B
template <class T> requires (sizeof(T) == 8) long f(T);
#endif
namespace ns {
int u = sizeof(g1(1)) + sizeof(g2(1));
template <class T> auto g1(T) -> decltype(f<T>)* { return nullptr; }
template <class T> auto g2(T) -> decltype(f<T>)* { return nullptr; }
}
