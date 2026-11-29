#include "dep/d.h"
namespace acme { inline int f0() { return 0; } }
int r = acme::f0() + legacy::hook(1);
