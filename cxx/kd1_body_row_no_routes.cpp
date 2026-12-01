namespace ext { template <class T> struct A { T a[2]; constexpr T *begin() { return a; } constexpr const T *begin() const { return a; } };
  template <class C> constexpr auto begin(C &c) -> decltype(c.begin()) { return c.begin(); }
  template <class C> constexpr auto begin(const C &c) -> decltype(c.begin()) { return c.begin(); } }
namespace legacy { namespace adl_detail { using ext::begin;
  template <class R> constexpr auto begin_impl(R &&r) -> decltype(begin(static_cast<R &&>(r))) {
    return begin(static_cast<R &&>(r));
  } }
  struct K { int v; }; }
int main() { ext::A<int> v{{0, 1}}; return *legacy::adl_detail::begin_impl(v) + legacy::K{}.v; }
