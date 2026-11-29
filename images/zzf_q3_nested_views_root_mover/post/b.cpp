#include "x.h"
int g(legacy::M &m) { return m.v; }
namespace acme {
struct Mine {};
}
acme::Mine gm;
