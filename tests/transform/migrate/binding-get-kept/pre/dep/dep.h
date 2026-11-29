#pragma once
namespace std {
using size_t = decltype(sizeof(0));
template <class T>
struct tuple_size;
template <size_t I, class T>
struct tuple_element;
}
namespace legacy {
struct DepPair {
  int x;
  int y;
};
}
namespace std {
template <>
struct tuple_size<legacy::DepPair> {
  static constexpr size_t value = 2;
};
template <size_t I>
struct tuple_element<I, legacy::DepPair> {
  using type = int;
};
}
