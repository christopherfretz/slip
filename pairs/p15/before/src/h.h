#pragma once
#include "lib.h"
namespace legacy {
struct W { int x; };
inline int use(W w) { acme::vend::Rep<W, int>* r = nullptr; if (r) r->release(); return w.x; }
}
