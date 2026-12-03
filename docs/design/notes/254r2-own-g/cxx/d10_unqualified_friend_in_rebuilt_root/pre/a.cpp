#include "gen/g.h"
namespace legacy { int fr(int) { return G().secret; } int mv() { return 2; } }
int main() { return legacy::fr(1) + legacy::mv(); }
