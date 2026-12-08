#include <utility>
#include <tuple>
namespace acme { template <class U> void probe(U) {} }
namespace acme::v2 {
struct X { int v; };
template <class T> auto f(T t, int) -> decltype(probe(t), 1) { return 1; }
template <class T> int f(T, long) { return 2; }
int g(X x) { std::pair<X, int> p{x, 2}; std::tuple<X, long> t{x, 4}; return f(x, 0L) + p.second + std::get<0>(t).v; }
}
int main() { return acme::v2::g(acme::v2::X{3}); }
