#include "x.h"
int f(legacy::S &s, legacy::M &m) { return s.v + m.v + legacy::detail::D{}.v; }
namespace legacy {
struct Mine {};
}
legacy::Mine gm;
