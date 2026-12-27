#include "dep/dep.h"
namespace legacy { int run() { return ::legacy::fn(other::R()); } }
int main() { return legacy::run(); }
