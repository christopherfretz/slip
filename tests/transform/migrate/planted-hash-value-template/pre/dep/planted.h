#pragma once
namespace acme {
template <class T>
constexpr int hash_value(T &) {
  return 2;
}
}
