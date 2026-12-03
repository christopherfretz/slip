#pragma once
namespace acme {
inline namespace I {
template <class T> struct X {
  template <class C> static constexpr int peek(C c) {
    if constexpr (requires { c.p; }) return 1; else return 3;
  }
};
}
}
namespace legacy {
struct C { template <class T> friend class ::acme::I::X; private: int p = 1; };
}
