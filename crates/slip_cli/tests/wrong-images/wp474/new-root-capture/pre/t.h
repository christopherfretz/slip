#pragma once
#include "n.h"
namespace legacy {
inline int f(int) { return 1; }
}
namespace client {
using legacy::f;
inline int g() { return f(1L); }
}
