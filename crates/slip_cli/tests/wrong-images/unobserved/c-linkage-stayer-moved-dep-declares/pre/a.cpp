#include "dep/d.h"
namespace legacy {
extern "C" int w() { return 1; }
int m() { return 2; }
}
int u() { return dep_use() + legacy::m(); }
