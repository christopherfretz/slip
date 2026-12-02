#include "dep.h"
namespace acme { int s() { return 1; } }
int u() { return legacy::d(legacy::D{2}) + acme::s(); }
