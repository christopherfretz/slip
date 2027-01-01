// As DiagnosticsYamlTest.cpp (hand edit 10): a using-declaration beside a directive for the new namespace.
#include "dep.h"
#include "res.h"
using namespace neu;
using namespace legacy::tooling;
using legacy::tooling::Diagnostic;
static Diagnostic make(Ref r) { Diagnostic d; d.b = r.v; return d; }
int main() { return make(Ref()).b; }
