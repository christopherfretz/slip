#include "api.h"
namespace acme {
#include "gen/frag.inc"
int mv() { return 1; }
}
int main() { return acme::mv(); }
