#include "dep.h"
namespace acme { CELL inline int run() { return 2; } }
int use() { return acme::cell(0) + acme::run(); }
