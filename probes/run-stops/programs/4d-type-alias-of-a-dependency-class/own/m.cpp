#include "d.h"
namespace legacy { using A = D; inline int k(A a) { return a.v; } }
int main() { return legacy::k({}); }
