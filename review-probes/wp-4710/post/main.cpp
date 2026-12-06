#include "lookup.h"
using namespace legacy;
using namespace ::mason;
Box<int> ::legacy::vfs::f() { return {7}; }
int main() { return ::legacy::vfs::f().value - 7 + outside() + stays(); }
