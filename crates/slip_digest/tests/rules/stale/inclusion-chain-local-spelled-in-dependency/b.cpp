#include "dep.h"
namespace legacy { CELL }
namespace acme { int h; }
int u() { return legacy::cell(1) + acme::h; }
