#include "x.h"
int f(acme::S &s) { return s.g(); }
namespace acme {
struct Mine {};
}
acme::Mine gm;
