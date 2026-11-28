#include "dep.h"
namespace acme { int x() { return 1; } }
namespace legacy {
  int g() { return 2; }
  template <class T> auto f(T t) -> decltype([] { return 1; }(), t.size());
}
int u(acme::Dep *) { return acme::x() + legacy::g(); }
