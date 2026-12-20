// Cause D. Requalifying `f` inside the macro argument (to keep it resolving
// to old_root::f after the enclosing code moves) lengthens the stringized
// literal: the failed attempt old_root::operator<< <sink&, char[N]> becomes
// <sink&, char[N+k]>. The holder of the place is the lambda's call operator
// in t(), which has no unit of its own.
// Expected: the holder projects to t()'s unit; the attempt is proven by
// holder equality (WP-345, which names this case).
// Observed: `place/no-holder-unit`.
#include <type_traits>
#include <utility>
namespace old_root {
struct sink {};
template <class O, class T>
std::enable_if_t<!std::is_reference_v<O>, O &&> operator<<(O &&o, const T &) {
  return std::move(o);
}
inline sink &operator<<(sink &s, const char *) { return s; }
inline int f() { return 0; }
} // namespace old_root
#define CHECK(x) do { old_root::sink s; if (x) s << #x ": failed"; } while (0)
template <class F> struct scope_exit { F f; ~scope_exit() { f(); } };
void t() {
  using namespace old_root;
  auto e = scope_exit<void (*)()>{[] { CHECK(f()); }};  // post: CHECK(::old_root::f())
}
