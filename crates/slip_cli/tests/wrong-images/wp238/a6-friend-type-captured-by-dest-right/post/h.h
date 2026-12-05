#pragma once
#include "dep/d.h"
namespace acme {
struct X { template <class T> static constexpr int peek(T t) { return requires { t.p; } ? 1 : 3; } };
namespace inner { struct C { friend ::acme::X; private: int p = 1; }; }
}
