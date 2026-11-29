#pragma once
namespace legacy {
struct Dep {
  int v;
};
}
namespace dep {
template <class T>
constexpr int call(const T &x) {
  return hook(x);
}
}
