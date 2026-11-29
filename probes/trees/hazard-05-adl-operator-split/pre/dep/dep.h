#pragma once
namespace legacy {
template <class T>
constexpr bool operator==(const T &a, const T &b) {
  return a.v == b.v;
}
}
