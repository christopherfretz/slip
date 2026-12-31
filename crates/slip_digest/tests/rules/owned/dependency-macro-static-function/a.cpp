#include "dep.h"
namespace legacy { CELL inline int run() { return 2; } }
int use() { return legacy::cell(0) + legacy::run(); }
