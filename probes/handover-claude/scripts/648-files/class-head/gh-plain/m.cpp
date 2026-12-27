#include "dep/dep.h"
namespace legacy { struct X { struct Inner; }; }
struct X::Inner { int value = 7; };
int main() { return X::Inner{}.value; }
