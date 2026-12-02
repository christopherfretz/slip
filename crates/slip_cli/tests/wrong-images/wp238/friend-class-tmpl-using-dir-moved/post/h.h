#pragma once
namespace legacy {
namespace sub {
template <class T> struct X {
  template <class C> static constexpr int peek(C c) {
    if constexpr (requires { c.p; }) return 1; else return 3;
  }
};
}
struct C { template <class T> friend class X; private: int p = 1; };
}
namespace acme {
using namespace legacy::sub;
struct Other {};
}
