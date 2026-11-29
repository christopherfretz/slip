#include "y.h"
int u() { return acme::P<int>{}.v + acme::P<long>{}.v + legacy::w(); }
namespace acme {
struct Mine {};
}
acme::Mine gm;
