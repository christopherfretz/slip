#include "x.h"
int f(acme::Y &y, legacy::Z &z) { return y.v + z.v + acme::cu(); }
namespace acme {
struct Mine {};
}
acme::Mine gm;
