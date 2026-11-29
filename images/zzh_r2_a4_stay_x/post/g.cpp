#include "x.h"
namespace acme {
int g() { extern int x; return x; }
int h2() { int h(); return h(); }
}
