#include "dep.h"
namespace [[deprecated("old")]] acme { int mine(); }
int u() { return acme::mine(); }
