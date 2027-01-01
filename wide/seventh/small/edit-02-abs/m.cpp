// As CommentSema.cpp and SemaLookup.cpp (hand edits 2 and 9), and `toString` of SanitizerArgs.cpp (13): the new namespace hides a global function.
#include "dep.h"
#include "res.h"
namespace legacy { int distance(int a, int b) { return abs(a - b); } }
int main() { return legacy::distance(1, 1); }
