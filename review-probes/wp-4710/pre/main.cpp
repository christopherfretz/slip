#include "lookup.h"
using namespace legacy;
Box<int> vfs::f() { return {7}; }
int main() { return vfs::f().value - 7 + outside() + stays(); }
