template <class T> void f(T);
namespace ns {
#define DECL(n, d) template <class T> auto n(T) -> decltype(d)*;
DECL(g, f<T>)
}
#ifdef B
template <class T> requires (sizeof(T) == 8) long f(T);
#endif
namespace ns {
int u = sizeof(g(1));
template <class T> auto g(T) -> decltype(f<T>)* { return nullptr; }
}
