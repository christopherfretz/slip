#include "declarations.h"
namespace legacy { namespace cl { template class Box<int>; } }
int main() { return legacy::cl::Box<int>{legacy::unrelated()}.value; }
