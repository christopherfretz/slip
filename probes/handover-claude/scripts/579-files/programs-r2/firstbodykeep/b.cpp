#include "fwd.h"
namespace legacy {
#define TWO void keep(); int f();
TWO
}
namespace legacy { int u2() { return HEAD(); } }
