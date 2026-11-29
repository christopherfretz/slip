#pragma once
namespace legacy {
template <class T>
constexpr int dep_fn(const T &x) {
  return x.v;
}
}
