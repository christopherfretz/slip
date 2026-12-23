#include "s.h"
#include "k.h"
namespace legacy { int z(S s) { return s.m(); } }
int main() { return legacy::z(legacy::S{3}) + legacy::k() - 7; }
