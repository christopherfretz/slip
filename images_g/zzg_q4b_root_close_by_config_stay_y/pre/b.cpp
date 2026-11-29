#include "x.h"
int g(legacy::Y &y) { return y.v + legacy::detail::W{}.v; }
namespace legacy {
struct Mine {};
}
legacy::Mine gm;
