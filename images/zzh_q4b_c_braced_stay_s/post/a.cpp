#include "x.h"
int f(legacy::S &s) { return s.g(); }
namespace acme {
struct Mine {};
}
acme::Mine gm;
