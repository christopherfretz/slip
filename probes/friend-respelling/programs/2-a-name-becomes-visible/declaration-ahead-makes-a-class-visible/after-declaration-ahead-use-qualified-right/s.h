#pragma once
#include "dep/dep.h"
struct M {};
inline int pick(M*) { return 1; }
inline int pick(void*) { return 2; }
namespace acme { class M; }
namespace legacy { class S { friend class ::acme::M; int v = 7; public: S() {}  }; }
namespace acme { inline int use() { return pick((::M*)nullptr); } class M { public: static int get(::legacy::S& s) { return s.v; } }; }
