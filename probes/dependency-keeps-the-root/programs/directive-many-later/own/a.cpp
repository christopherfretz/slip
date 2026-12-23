#include "d.h"
#include "a.h"
using namespace legacy;
using namespace GPU;
namespace {
constexpr GPU::Kind Table[] = {K_NONE, GPU::K_ONE, K_TWO};
}
int legacy::GPU::parse(int i) { return base(Table[i]); }
int GPU::later0(GPU::Kind k) { return k; }
int GPU::later1(GPU::Kind k) { return k; }
int GPU::later2(GPU::Kind k) { return k; }
int GPU::later3(GPU::Kind k) { return k; }
int GPU::later4(GPU::Kind k) { return k; }
int GPU::later5(GPU::Kind k) { return k; }
int GPU::later6(GPU::Kind k) { return k; }
int GPU::later7(GPU::Kind k) { return k; }
int GPU::later8(GPU::Kind k) { return k; }
int main() { return parse(2) + GPU::parse(1); }
