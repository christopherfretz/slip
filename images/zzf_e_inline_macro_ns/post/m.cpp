#include "d.h"
#define NS_OPEN
#define NS_CLOSE
#include "x.h"
#undef NS_OPEN
#undef NS_CLOSE
#define NS_OPEN inline namespace inner {
#define NS_CLOSE }
#include "x.h"
int g(legacy::Y &y) { return y.v; }
namespace acme {
struct Mine {};
}
acme::Mine gm;
