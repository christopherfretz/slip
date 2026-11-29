namespace legacy { struct Y; }
#include "r.h"
int f(legacy::Y &y) { return y.v; }
namespace acme {
struct Mine {};
}
acme::Mine gm;
