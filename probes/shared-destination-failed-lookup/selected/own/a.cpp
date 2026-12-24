#include "dep/d.h"
#include <type_traits>

namespace legacy {
struct Ref { int n = 3; };
template <class T> int toJSON(const T &) { return 9; }
namespace json {
class Value;
template <class T> struct Opt { T t; };
template <class T> Value toJSON(const Opt<T> &o);
class Value {
public:
  int k = 0;
  explicit Value(int i) : k(i) {}
  template <class T, class = std::enable_if_t<std::is_same_v<Value, decltype(toJSON(*(const T *)nullptr))>>,
            Value * = nullptr>
  Value(const T &v) : k(40) {}
  template <class T> Value(const T &v, ...) : k(7) {}
};
template <class T> Value toJSON(const Opt<T> &o) { return Value(int(o.t) + 1); }
}
}
using namespace legacy;

int use() { Ref r; json::Value v(r); return v.k; }
int *b = &Start<long>::v;
int *a = &Start<int>::v;
int z = sizeof(Starts<int>);
int main() { return use() == 7 ? n : 9; }
