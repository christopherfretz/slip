#include "other.h"
int u() { return legacy::P<int>{}.v + legacy::P<int *>{}.q + legacy::w() + other::O{}.v; }
namespace acme {
struct Mine {};
}
acme::Mine gm;
