#pragma once
#include "dep/dep.h"
namespace acme { bool operator==(const ::legacy::S&, const ::legacy::S&); }
namespace legacy { class S { friend bool (::acme::operator==)(const S&, const S&); int v = 7; public: S() {} operator int() const { return n; } int n = 0; }; }
namespace legacy { using ::acme::operator==; }
namespace acme { inline bool operator==(const ::legacy::S&, const ::legacy::S&) { return true; } }
