#include "gen/g.h"
namespace legacy { int fr(int) { return G().secret; } }
namespace acme { int mv() { return 2; } }
int main() { return legacy::fr(1) + acme::mv(); }
