#include "api.h"
#include "gen/inst.h"
namespace acme { int mv() { return 2; } }
int main() { return legacy::kf(1) + acme::mv(); }
