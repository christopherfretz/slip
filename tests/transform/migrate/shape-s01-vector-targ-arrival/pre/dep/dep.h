#pragma once
namespace lib {
template <class T>
struct vector {};
}
namespace acme {
template <class C>
constexpr int process(C &) {
  return 2;
}
}
