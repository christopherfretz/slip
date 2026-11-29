#pragma once
namespace acme {
template <class T>
constexpr int operator+(const T &, const T &) {
  return 99;
}
}
