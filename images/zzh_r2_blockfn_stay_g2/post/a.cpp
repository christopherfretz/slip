#include "x.h"
int f(acme::Y &y, acme::Z &z) { return y.v + z.v + legacy::g2(); }
int main() { return 0; }
namespace acme {
struct Mine {};
}
acme::Mine gm;
