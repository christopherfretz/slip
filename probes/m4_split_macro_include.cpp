template <class T> void f(T);
namespace ns {
#define HEAD template <class T> auto g(T) ->
HEAD
#include "ret.inc"
;
}
#ifdef B
template <class T> requires (sizeof(T) == 8) long f(T);
#endif
namespace ns {
int u = sizeof(g(1));
template <class T> auto g(T) -> decltype(f<T>)* { return nullptr; }
}
//@file ret.inc
decltype(f<T>)*
