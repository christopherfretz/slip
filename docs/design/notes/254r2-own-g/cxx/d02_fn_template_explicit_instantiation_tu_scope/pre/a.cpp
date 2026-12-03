#include "api.h"
#include "gen/inst.inc"
namespace legacy { int mv() { return 2; } }
int main() { return legacy::kf(1) + legacy::mv(); }
