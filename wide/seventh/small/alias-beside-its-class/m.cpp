// As toAPValue.cpp. Before the move `Int` finds the alias only; after it also the class that the alias names: one type, no error.
#include "res.h"
using namespace legacy;
using namespace legacy::inner;
int main() { Here h; Int i; Other o; return i.v + o.i.v; }
