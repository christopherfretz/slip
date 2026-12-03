#include "api.h"
namespace legacy {
#include "gen/frag.inc"
}
namespace acme {
int mv() { return 1; }
}
int main() { return acme::mv(); }
