#include <utility>
#include <tuple>
extern "C" int puts(const char *);
inline int note() { puts("registered"); return 1; }
template <class T> struct Reg { static int r; };
template <class T> int Reg<T>::r = note();
namespace acme { template <class U> auto s(U *) { return (void)&Reg<U>::r, 1; } }
int s(...);
namespace acme::v2 {
struct S { int v; };
template <class T, int = sizeof(s((T *)0))> int call() { std::pair<T, int> p{T{1}, 2}; std::tuple<T, long> t{T{3}, 4}; return p.second + std::get<0>(t).v; }
}
int main() { return acme::v2::call<acme::v2::S>(); }
