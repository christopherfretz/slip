#include "dep.h"
namespace acme { extern "C++" { USE_Q() } }
int use() { return acme::q(1); }
