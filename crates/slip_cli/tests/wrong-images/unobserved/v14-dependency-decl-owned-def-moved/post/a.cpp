#include "dep/d.h"
namespace acme { int d(int x) { return x; } int m() { return 1; } } int u() { return legacy::d(1) + acme::m(); }
