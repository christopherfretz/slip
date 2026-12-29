#include "lib.h"
using namespace legacy; namespace acme { } using namespace ::acme;
using namespace acme;
namespace acme { namespace proj { struct Rec { int v; }; } }
int f() { ::legacy::proj::Ext x{1}; ::acme::proj::Rec r{2}; return x.e + r.v; }
int main() { return f() - 3; }
