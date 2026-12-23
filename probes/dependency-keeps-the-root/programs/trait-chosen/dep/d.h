#pragma once
#include "kit.h"
namespace legacy {
template <class T> kit::sink &operator<<(kit::sink &s, const T &v) { s.n += v.v; return s; }
}
