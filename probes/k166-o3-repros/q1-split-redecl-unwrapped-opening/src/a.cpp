#include "fwd.h"
namespace legacy {
struct Sem { int v = 1; };
inline int use(const Sem &s) { return s.v; }
}
int main() { return legacy::use(legacy::Sem()) + legacy::keep1() + legacy::keep2() + legacy::other() - 4; }
