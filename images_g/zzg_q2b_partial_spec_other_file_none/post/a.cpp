#include "other.h"
int u() { return acme::P<int>{}.v + acme::P<int *>{}.q + legacy::w() + other::O{}.v; }
namespace acme {
struct Mine {};
}
acme::Mine gm;
