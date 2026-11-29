#include "x.h"
int g(legacy::M &m) { return m.v; }
namespace legacy {
struct Mine {};
}
legacy::Mine gm;
