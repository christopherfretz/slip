#include "d.h"
namespace [[deprecated("old")]] legacy { int mine(); }
int u() { return legacy::mine(); }
