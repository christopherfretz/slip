#include "y.h"
int u() { return legacy::P<int>{}.v + legacy::P<long>{}.v + legacy::w(); }
namespace acme {
struct Mine {};
}
acme::Mine gm;
