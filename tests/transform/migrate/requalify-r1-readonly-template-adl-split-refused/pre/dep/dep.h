#pragma once
namespace legacy {
template <class T>
constexpr int hook(const T &x) {
  return x.v;
}
}
namespace dep {
template <class T>
constexpr int call(const T &x) {
  return hook(x);
}
}
