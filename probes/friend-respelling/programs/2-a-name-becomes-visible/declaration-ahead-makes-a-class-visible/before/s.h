#pragma once
#include "dep/dep.h"
struct M {};
inline int pick(M*) { return 1; }
inline int pick(void*) { return 2; }
namespace legacy { class S { friend class M; int v = 7; public: S() {}  }; }
namespace legacy { inline int use() { return pick((M*)nullptr); } class M { public: static int get(S& s) { return s.v; } }; }
