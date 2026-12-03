#include "d.h"
extern "C" { namespace legacy { int mine(int); } }
int u() { return legacy::mine(1); }
