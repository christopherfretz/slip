#include "dep/d.h"
namespace legacy { int d(int x) { return x; } int m() { return 1; } } int u() { return legacy::d(1) + legacy::m(); }
