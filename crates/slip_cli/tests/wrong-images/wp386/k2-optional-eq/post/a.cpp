#include <optional>
namespace n {
struct MA : std::optional<int> {};
bool operator==(MA, std::nullopt_t);
inline MA copy(const MA &x) { return x; }
} // namespace n
namespace b {
struct M {
  int v;
  friend bool operator==(const M &l, const M &r) { return l.v == r.v; }
};
} // namespace b
bool eq(const std::optional<b::M> &x, const std::optional<b::M> &y) { return x == y; }
