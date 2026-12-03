#include "api.h"
#include "gen/inst.inc"
namespace acme { int mv() { return 2; } }
int main() { return acme::kf(1) + acme::mv(); }
