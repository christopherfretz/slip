#define DECL
#include "x.h"
#undef DECL
#define DECL struct Y { int v; };
namespace other {
#include "x.h"
}
namespace legacy {
struct Mine {};
}
legacy::Mine gm;
int g(other::legacy::Y &y) { return y.v; }
