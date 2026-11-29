#pragma once
namespace acme {
template <class T>
constexpr int swap(T &, T &) {
  return 2;
}
}
