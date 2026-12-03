#include "api.h"
namespace legacy {
#include "gen/frag.inc"
int mv() { return 1; }
}
int main() { return legacy::mv(); }
