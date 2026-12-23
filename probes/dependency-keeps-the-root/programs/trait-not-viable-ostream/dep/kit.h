#pragma once
#include <ostream>
#include <sstream>
#include <utility>
namespace kit {
using sink = std::ostream;
struct blocker {};
void operator<<(blocker, blocker);
struct stream_printer {
  template <class T> static auto print(const T &v, sink *s) -> decltype((void)(*s << v)) { *s << v; }
};
struct fallback_printer {
  template <class T> static void print(const T &, sink *s) { *s << 40; }
};
template <class T, class E, class P, class... Ps> struct find_first : find_first<T, E, Ps...> {};
template <class T, class P, class... Ps>
struct find_first<T, decltype(P::print(std::declval<const T &>(), nullptr)), P, Ps...> { using type = P; };
template <class T> int show(const T &v) {
  std::ostringstream s;
  find_first<T, void, stream_printer, fallback_printer>::type::print(v, &s);
  return (int)s.str().size() + 40;
}
}
