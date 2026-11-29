#include "x.h"
int g(acme::Y &y) { return y.v + acme::detail::W{}.v; }
namespace acme {
struct Mine {};
}
acme::Mine gm;
