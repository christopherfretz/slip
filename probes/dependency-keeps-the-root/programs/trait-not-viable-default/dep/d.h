#ifndef DEP_D_H
#define DEP_D_H
#include <type_traits>
#include <utility>
namespace legacy {
struct raw_stream { int n = 0; };
inline raw_stream &operator<<(raw_stream &s, int v) { s.n += v; return s; }
template <typename S, typename T>
std::enable_if_t<!std::is_reference_v<S> && std::is_base_of_v<raw_stream, S>, S &&> operator<<(S &&s, const T &v) {
  s << v;
  return std::move(s);
}
template <long N> struct number { static constexpr long value = N; };
template <long N> struct scale { static constexpr long value = number<N>::value; };
template <class R, class P> struct length {
  R r;
  length() = default;
  template <class R2, class P2, class = std::enable_if_t<P::value != 0>>
  constexpr length(const length<R2, P2> &d) : r(d.r) {}
};
raw_stream &operator<<(raw_stream &, length<long, scale<1000>>);
}
#endif
