namespace other { inline int k() { return 4; } }
namespace N = other;
#include "s.inc"
int o() { return k(); }
