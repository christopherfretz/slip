#include "api.h"
#include "gen/inst.h"
namespace legacy { int mv() { return 2; } }
int main() { return legacy::kf(1) + legacy::mv(); }
