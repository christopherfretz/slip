#pragma once
namespace legacy {
template <class T>
constexpr bool isa(int v) {
  return v == static_cast<int>(sizeof(T));
}
}
