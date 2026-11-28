#include "dep.h"
namespace other { int y() { return 1; } }
namespace legacy {
  int g() { return 2; }
  template <class T> auto f(T t) -> decltype([] { return 1; }(), t.size());
}
int u(acme::Dep *) { return other::y() + legacy::g(); }
