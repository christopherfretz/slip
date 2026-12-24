#pragma once
#include "dep/dep.h"
namespace acme { class M; }
namespace legacy { class S { friend class ::acme::M; int v = 7; public: S() {}  }; }
