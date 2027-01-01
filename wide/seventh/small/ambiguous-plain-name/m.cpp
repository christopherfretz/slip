// As TransferTest.cpp. `Value` finds one class before the move and two different ones after it.
#include "dep.h"
#include "res.h"
namespace {
using namespace legacy;
using namespace flow;
int f() { Value v; return v.w; }
}
int main() { return f(); }
