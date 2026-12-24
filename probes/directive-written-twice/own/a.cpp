#include "dep/d.h"
#include "own/b.h"
#include "own/keep.h"
using namespace legacy;
using namespace sys;
int P::id() { return 7; }
#include "own/x.inc"
int main() { B b; Kept k; return b.v + P::id() + P::two(); }
