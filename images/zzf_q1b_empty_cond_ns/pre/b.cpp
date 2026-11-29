#include "x.h"
int gs(legacy::S &s) { return s.v; }
namespace legacy {
struct Mine {};
}
legacy::Mine gm;
