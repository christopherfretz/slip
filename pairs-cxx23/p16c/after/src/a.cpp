#include "lib.h"
#include "h.h"
using namespace legacy; namespace acme { } using namespace ::acme;
using namespace acme;
int f() { ::legacy::vend::Date d{1}; proj::Rec r{2}; return d.d + r.v; }
int main() { return f() - 3; }
