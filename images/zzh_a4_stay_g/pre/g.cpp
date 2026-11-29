#include "x.h"
namespace legacy {
int g() { extern int x; return x; }
int h2() { int h(); return h(); }
}
