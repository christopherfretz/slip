#include "api.h"
#include "gen/inst.h"
namespace acme { int mv() { return 2; } }
int main() { return acme::kf(1) + acme::mv(); }
