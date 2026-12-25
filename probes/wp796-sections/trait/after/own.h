#pragma once
#include "dep/w.h"
namespace acme {
struct K { int k = 0; };
inline int operator%(other::W, int) { return 11; }
}
#include "dep/t.h"
