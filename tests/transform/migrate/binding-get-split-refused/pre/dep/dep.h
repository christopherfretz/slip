#pragma once
namespace std {
using size_t = decltype(sizeof(0));
template <class T>
struct tuple_size;
template <size_t I, class T>
struct tuple_element;
}
namespace legacy {
template <std::size_t I, class T>
constexpr int get(const T &p) {
  if constexpr (I == 0) {
    return p.x;
  } else {
    return p.y;
  }
}
}
