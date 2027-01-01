// p73c: p73 with std::tuple_size<...>::value in place of the variable template std::tuple_size_v<...>.
#include <tuple>
#include <utility>
#include <type_traits>
template <typename F, typename Tuple, std::size_t... Idx>
auto ApplyImpl(F&& f, Tuple&& args, std::index_sequence<Idx...>)
    -> decltype(std::forward<F>(f)(std::get<Idx>(std::forward<Tuple>(args))...)) {
    return std::forward<F>(f)(std::get<Idx>(std::forward<Tuple>(args))...);
}
template <typename F, typename Tuple>
auto Apply(F&& f, Tuple&& args) -> decltype(ApplyImpl(
    std::forward<F>(f), std::forward<Tuple>(args),
    std::make_index_sequence<std::tuple_size<std::remove_reference_t<Tuple>>::value>())) {
    return ApplyImpl(std::forward<F>(f), std::forward<Tuple>(args),
                     std::make_index_sequence<std::tuple_size<std::remove_reference_t<Tuple>>::value>());
}
namespace legacy::proj {
struct Item { int v = 0; };
inline int get(const Item& i) { return i.v; }
}  // namespace legacy::proj
int main() { return Apply(legacy::proj::get, std::tuple<legacy::proj::Item>{}); }
