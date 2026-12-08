#include <utility>
#include <tuple>
#include <type_traits>
namespace acme { template <class U> int probe(U *) { return 7; } }
namespace acme::v2 {
struct S { int v; };
template <class T, class = void> struct has_probe : std::false_type {};
template <class T> struct has_probe<T, std::void_t<decltype(probe((T *)0))>> : std::true_type {};
template <class T> int call() {
  std::pair<T, int> p{T{1}, 2}; std::tuple<T, long> t{T{3}, 4};
  if constexpr (has_probe<T>::value) return 100; else return p.second + std::get<0>(t).v;
}
}
int main() { return acme::v2::call<acme::v2::S>(); }
