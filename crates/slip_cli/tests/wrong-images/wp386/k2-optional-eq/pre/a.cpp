#include <optional>
namespace n {
struct MA : std::optional<int> {};
bool operator==(MA, std::nullopt_t);
inline MA copy(const MA &x) { return x; }
struct M {
  int v;
  friend bool operator==(const M &l, const M &r) { return l.v == r.v; }
};
} // namespace n
bool eq(const std::optional<n::M> &x, const std::optional<n::M> &y) { return x == y; }
