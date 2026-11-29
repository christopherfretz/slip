#include "x.h"
int g(legacy::M &m) { return m.v + legacy::v2::detail::s2(); }
namespace acme {
struct Mine {};
}
acme::Mine gm;
