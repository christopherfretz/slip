#include "dep.h"
namespace legacy { CELL int h; }
int u() { return legacy::cell(1) + legacy::h; }
