#pragma once
#include "dep/dep.h"
namespace legacy { class M; }
namespace legacy { class S { friend class M; int v = 7; public: S() {}  }; }
namespace legacy { class M { public: template <class T> static auto get(T& t, int) -> decltype(t.v) { return t.v; } template <class T> static int get(T&, long) { return 1; } }; }
