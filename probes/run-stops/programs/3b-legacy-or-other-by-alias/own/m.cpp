namespace legacy { inline int k() { return 3; } }
namespace N = legacy;
#include "s.inc"
int o();
int main() { return k() + o(); }
