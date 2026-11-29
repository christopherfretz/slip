#define DECL
#include "x.h"
#undef DECL
#define DECL struct Y { int v; };
namespace other {
#include "x.h"
}
namespace acme {
struct Mine {};
}
acme::Mine gm;
int g(other::legacy::Y &y) { return y.v; }
