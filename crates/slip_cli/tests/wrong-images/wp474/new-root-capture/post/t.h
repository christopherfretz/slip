#pragma once
#include "n.h"
namespace acme {
inline int f(int) { return 1; }
}
namespace client {
using acme::f;
inline int g() { return f(1L); }
}
