#include "all.h"
namespace legacy { int use0(tok::Kind k); }
int main() { return legacy::tok::spell(legacy::tok::Kind(1)) + legacy::use0(legacy::tok::Kind(1)); }
