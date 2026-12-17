#include "d.h"
namespace [[deprecated("old")]] acme { int mine() { return 1; } }
int u() { return acme::mine(); }
