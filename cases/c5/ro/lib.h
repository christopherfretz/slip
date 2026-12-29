#pragma once
#include <type_traits>
namespace vend {
template <class V> struct It {
  typedef It<typename std::remove_const<V>::type> NcIt;
  It() : p(nullptr) {}
  template <class N>
  It(const N& o, typename std::enable_if<std::is_convertible<N, NcIt>::value, int>::type = 0) : p(static_cast<const NcIt&>(o).p) {}
  V* p;
};
template <class T> struct Box { T t; };
}
