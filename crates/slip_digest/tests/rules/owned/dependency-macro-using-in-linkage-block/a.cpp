#include "dep.h"
namespace legacy { extern "C++" { USE_Q() } }
int use() { return legacy::q(1); }
