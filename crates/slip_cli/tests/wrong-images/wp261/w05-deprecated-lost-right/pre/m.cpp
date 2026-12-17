#include "d.h"
namespace [[deprecated("old")]] legacy { int mine() { return 1; } }
int u() { return legacy::mine(); }
