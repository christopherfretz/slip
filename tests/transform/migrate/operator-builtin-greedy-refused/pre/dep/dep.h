#pragma once
namespace acme {
template <class E>
constexpr int operator|(E, E) {
  return 11;
}
}
