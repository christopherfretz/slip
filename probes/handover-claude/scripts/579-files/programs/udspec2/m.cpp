#include "dep/old.h"
#include "fwd.h"
template<> struct V<int> { };
namespace legacy { int other() { return 1; } }
