#include "d.h"
extern "C" { namespace acme { int mine(int); } }
int u() { return acme::mine(1); }
