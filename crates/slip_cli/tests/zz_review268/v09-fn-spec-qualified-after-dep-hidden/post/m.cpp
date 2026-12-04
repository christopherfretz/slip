#include "d.h"
namespace acme { int mine() { return 1; } }
template <> int legacy::tf<int>(int) { return 3; }
