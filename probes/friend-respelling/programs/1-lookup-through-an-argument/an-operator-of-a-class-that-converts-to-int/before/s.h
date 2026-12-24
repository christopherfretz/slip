#pragma once
#include "dep/dep.h"
namespace legacy { class S { friend bool operator==(const S&, const S&); int v = 7; public: S() {} operator int() const { return n; } int n = 0; }; }
namespace legacy { inline bool operator==(const S&, const S&) { return true; } }
