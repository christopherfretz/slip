#include "x.h"
int f(legacy::Y &y, acme::Z &z) { return y.v + z.v + acme::ua(); }
int main() { return 0; }
namespace acme {
struct Mine {};
}
acme::Mine gm;
