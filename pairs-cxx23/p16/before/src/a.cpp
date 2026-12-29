#include "lib.h"
using namespace legacy;
using namespace acme;
namespace legacy { namespace proj { struct Rec { int v; }; } }
int f() { proj::Ext x{1}; proj::Rec r{2}; return x.e + r.v; }
int main() { return f() - 3; }
