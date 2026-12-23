#include "dep/dep.h"
namespace legacy { inline int size(long v) { return v + 40; } }
int dep::call() { return legacy::size(1); }
