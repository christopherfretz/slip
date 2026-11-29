#include "other.h"
int u() { return legacy::P<int>{}.v + legacy::P<int *>{}.q + legacy::w() + other::O{}.v; }
namespace legacy {
struct Mine {};
}
legacy::Mine gm;
