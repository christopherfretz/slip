#include "gen/x.h"
namespace acme { int h2() { return 1; } int mv() { return 2; } }
int main() { return acme::h2() + acme::mv(); }
