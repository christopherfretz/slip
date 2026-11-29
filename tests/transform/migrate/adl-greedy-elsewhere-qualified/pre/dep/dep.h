#pragma once
namespace legacy {
struct Dep {};
constexpr int process(const Dep &) { return 1; }
}
namespace acme {
template <class T>
constexpr int process(T &) {
  return 2;
}
}
