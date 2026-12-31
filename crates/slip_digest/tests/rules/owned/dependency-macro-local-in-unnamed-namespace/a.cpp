#include "dep.h"
namespace legacy { namespace in { CELL int run() { return cell(0) + width + Slot{2}.v; } } }
int use() { return legacy::in::run(); }
