#include "lib.h"
#include "h.h"
using namespace legacy;
using namespace acme;
int f() { vend::Date d{1}; proj::Rec r{2}; return d.d + r.v; }
int main() { return f() - 3; }
