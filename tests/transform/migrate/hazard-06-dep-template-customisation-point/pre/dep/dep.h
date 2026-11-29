#pragma once
namespace legacy {
struct Dep {
  int v;
};
}
namespace dep {
template <class T>
constexpr int hash_it(const T &x) {
  return hash_value(x);
}
}
