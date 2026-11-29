#pragma once
namespace legacy {
template <class T>
constexpr int helper(T x) {
  return x.v;
}
}
