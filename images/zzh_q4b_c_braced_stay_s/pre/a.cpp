#include "x.h"
int f(legacy::S &s) { return s.g(); }
namespace legacy {
struct Mine {};
}
legacy::Mine gm;
