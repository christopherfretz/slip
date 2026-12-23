#pragma once
#include <utility>
#if M
#include <typeinfo>
#endif
namespace kit {
struct sink { int n = 0; };
struct blocker {};
void operator<<(blocker, blocker);
template <class T, class E = void> struct stream_switch {
  static const T &printable(const T &v) { return v; }
};
template <class T> decltype(auto) printable(const T &v) { return stream_switch<T>::printable(v); }
struct stream_printer {
  template <class T> static auto print(const T &v, sink *s) -> decltype((void)(*s << kit::printable(v))) { *s << kit::printable(v); }
};
struct fallback_printer {
  template <class T> static void print(const T &, sink *s) { s->n += 40; }
};
template <class T, class E, class P, class... Ps> struct find_first : find_first<T, E, Ps...> {};
template <class T, class P, class... Ps>
struct find_first<T, decltype(P::print(std::declval<const T &>(), nullptr)), P, Ps...> { using type = P; };
template <class T> int show(const T &v) {
  sink s;
  find_first<T, void, stream_printer, fallback_printer>::type::print(v, &s);
  return s.n;
}
}
