// p73e: p73 narrowed: std::make_index_sequence<N>() as an argument in a return type's decltype, N dependent.
#include <utility>
template <typename F, typename T, std::size_t... I>
int Impl(F&& f, T&& t, std::index_sequence<I...>) { return std::forward<F>(f)(std::forward<T>(t)); }
template <typename F, typename T>
auto Apply(F&& f, T&& t) -> decltype(Impl(std::forward<F>(f), std::forward<T>(t), std::make_index_sequence<sizeof(T)>())) {
    return Impl(std::forward<F>(f), std::forward<T>(t), std::make_index_sequence<sizeof(T)>());
}
namespace legacy::proj {
struct Item { int v = 0; };
inline int get(const Item& i) { return i.v; }
}  // namespace legacy::proj
int main() { return Apply(legacy::proj::get, legacy::proj::Item{}); }
