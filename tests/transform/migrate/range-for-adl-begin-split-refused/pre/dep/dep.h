#pragma once
namespace legacy {
template <class T>
constexpr const int *begin(const T &x) {
  return x.data;
}
template <class T>
constexpr const int *end(const T &x) {
  return x.data + 2;
}
}
