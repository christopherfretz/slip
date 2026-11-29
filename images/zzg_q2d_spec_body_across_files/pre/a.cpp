#include "y.h"
int u() { return legacy::P<int>{}.v + legacy::P<long>{}.v + legacy::w(); }
namespace legacy {
struct Mine {};
}
legacy::Mine gm;
