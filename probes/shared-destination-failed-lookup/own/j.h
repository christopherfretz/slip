#pragma once
#include "dep/d.h"
#include <type_traits>
namespace legacy { struct Ref { int n = 3; };
namespace json { template <class T> struct Opt { T t; };
class Value; template <class T> Value toJSON(const Opt<T>& o);
class Value { public: int k = 0;
  Value(const Ref& r) : k(r.n) {}
  Value(int i) : k(i) {}
  template <class T, class = std::enable_if_t<std::is_same_v<Value, decltype(toJSON(*(const T*)nullptr))>>, Value* = nullptr>
  Value(const T& v) : Value(toJSON(v)) {}
};
template <class T> Value toJSON(const Opt<T>& o) { return Value(int(o.t) + 1); }
} }
