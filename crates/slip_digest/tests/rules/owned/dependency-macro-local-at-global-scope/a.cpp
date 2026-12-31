#include "dep.h"
namespace legacy { struct T; }
CELL(legacy::T)
int use() { return cell(nullptr); }
