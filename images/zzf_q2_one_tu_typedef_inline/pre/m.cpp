#define NS_OPEN
#define NS_CLOSE
#include "x.h"
#undef NS_OPEN
#undef NS_CLOSE
#define NS_OPEN inline namespace inner {
#define NS_CLOSE }
#include "x.h"
int u() { return legacy::before(); }
namespace legacy {
struct Mine {};
}
legacy::Mine gm;
