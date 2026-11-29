#include "x.h"
extern "C" int cf() { return 0; }
int f(legacy::S &s, legacy::Z &z) { return s.g() + z.v; }
namespace legacy {
struct Mine {};
}
legacy::Mine gm;
