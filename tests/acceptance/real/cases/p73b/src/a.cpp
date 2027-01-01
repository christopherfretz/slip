// p73b: p73 narrowed: only a function template whose return type is decltype of a call with a pack expansion.
#include <tuple>
#include <utility>
template <typename F, typename Tuple, std::size_t... Idx>
auto ApplyImpl(F&& f, Tuple&& args, std::index_sequence<Idx...>)
    -> decltype(std::forward<F>(f)(std::get<Idx>(std::forward<Tuple>(args))...)) {
    return std::forward<F>(f)(std::get<Idx>(std::forward<Tuple>(args))...);
}
namespace legacy::proj {
struct Item { int v = 0; };
inline int get(const Item& i) { return i.v; }
}  // namespace legacy::proj
int main() { return ApplyImpl(legacy::proj::get, std::tuple<legacy::proj::Item>{}, std::index_sequence<0>{}); }
