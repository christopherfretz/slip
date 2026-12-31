#include "dep.h"
namespace acme { struct T; }
CELL(acme::T)
int use() { return cell(nullptr); }
