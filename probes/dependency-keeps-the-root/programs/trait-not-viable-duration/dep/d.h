#pragma once
#include <chrono>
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
raw_stream &operator<<(raw_stream &, std::chrono::nanoseconds);
}
#endif
