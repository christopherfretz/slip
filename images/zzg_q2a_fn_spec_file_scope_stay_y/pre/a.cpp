#include "x.h"
template <> int legacy::f<int>() { return 1; }
int u(legacy::Y &y) { return y.v + legacy::f<int>() + legacy::w(); }
namespace legacy {
struct Mine {};
}
legacy::Mine gm;
