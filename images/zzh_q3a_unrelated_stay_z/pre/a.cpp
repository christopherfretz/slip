#include "x.h"
int f(legacy::Y &y, legacy::Z &z) { return y.v + z.v + other::O{}.v + std2::s() + anon(); }
namespace legacy {
struct Mine {};
}
legacy::Mine gm;
