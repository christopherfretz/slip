// p73d: p73 narrowed: a function template whose return type is decltype of a call to another function template.
#include <utility>
template <typename F, typename T>
auto Impl(F&& f, T&& t) -> decltype(std::forward<F>(f)(std::forward<T>(t))) {
    return std::forward<F>(f)(std::forward<T>(t));
}
template <typename F, typename T>
auto Apply(F&& f, T&& t) -> decltype(Impl(std::forward<F>(f), std::forward<T>(t))) {
    return Impl(std::forward<F>(f), std::forward<T>(t));
}
namespace legacy::proj {
struct Item { int v = 0; };
inline int get(const Item& i) { return i.v; }
}  // namespace legacy::proj
int main() { return Apply(legacy::proj::get, legacy::proj::Item{}); }
