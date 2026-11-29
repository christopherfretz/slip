#define DECL struct Y { int v; };
#include "x.h"
int g(legacy::Y &y) { return y.v; }
