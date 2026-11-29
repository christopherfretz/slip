#pragma once
namespace acme {
template <class E>
constexpr E operator|(E a, E b) {
  return E(int(a) | int(b) | 8);
}
}
