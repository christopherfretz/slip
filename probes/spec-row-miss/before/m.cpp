#include "own.h"
#include "dep/trait.h"
namespace legacy { int run() { return use(other::W{3}) + Trait<Has>::value; } }
int main() { return legacy::run(); }
