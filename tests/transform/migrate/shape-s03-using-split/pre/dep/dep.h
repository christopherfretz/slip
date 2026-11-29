#pragma once
namespace legacy {
struct A {};
constexpr int f(A) { return 1; }
}
namespace acme {
template <class T>
constexpr int f(T) {
  return 3;
}
}
