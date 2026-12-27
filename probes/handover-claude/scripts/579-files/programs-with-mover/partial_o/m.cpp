#include "fwd.h"
namespace legacy { template<class T> struct V<T *> { }; }

namespace legacy { int other() { return 1; } }
int zuse() { return legacy::other(); }
