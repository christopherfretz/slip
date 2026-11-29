#include "x.h"
namespace other { struct O { int v; }; }
namespace legacy {
template <class T> struct P<T *> { int q; };
}
