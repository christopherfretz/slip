#include "d.h"
#include "a.h"
using namespace legacy;
using namespace GPU;
namespace {
constexpr GPU::Kind Table[] = {K_NONE, GPU::K_ONE, K_TWO};
}
int legacy::GPU::parse(int i) { return base(Table[i]); }
int main() { return parse(2) + GPU::parse(1); }
