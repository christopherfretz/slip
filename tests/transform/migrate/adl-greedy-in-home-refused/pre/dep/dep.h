#pragma once
namespace lib {
template <class T>
struct Vec {};
}
namespace acme {
template <class C>
constexpr int process(C &) {
  return 2;
}
}
