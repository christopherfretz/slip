#include "x.h"
namespace legacy {
extern int x;
int g() { extern int x; return x; }
int h2() { return 0; }
}
