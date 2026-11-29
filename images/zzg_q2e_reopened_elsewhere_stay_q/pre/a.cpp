#include "x.h"
#include "z.h"
int f(legacy::v2::Y &y, legacy::v2::M &m) { return y.v + m.v + legacy::v2::Q{}.v + legacy::C{}.v; }
int fb(legacy::B &b) { return b.v; }
namespace legacy {
struct Mine {};
}
legacy::Mine gm;
