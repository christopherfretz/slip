#include "fwd.h"
namespace legacy { template<class T> int f(T) { return 4; } }
int legacy::keep() { return f(1); }
