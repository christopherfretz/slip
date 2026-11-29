#include "x.h"
int f(legacy::Y &y, legacy::Z &z) { return y.v + z.v + legacy::g2(); }
int main() { return 0; }
namespace legacy {
struct Mine {};
}
legacy::Mine gm;
