#include "dep.h"
namespace legacy { int s() { return 1; } }
int u() { return legacy::d(legacy::D{2}) + legacy::s(); }
