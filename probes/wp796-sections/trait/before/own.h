#pragma once
#include "dep/w.h"
namespace legacy {
struct K { int k = 0; };
inline int operator%(other::W, int) { return 11; }
}
#include "dep/t.h"
