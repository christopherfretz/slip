#pragma once
#include "dep/d.h"
namespace acme {
template <class U> constexpr int g(U u) { if constexpr (requires { u.p; }) return 1; else return 3; }
namespace inner { struct C { friend constexpr int ::acme::g<>(C); private: int p = 1; }; }
}
