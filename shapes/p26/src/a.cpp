#include "lib.h"
#include "dev.h"
namespace legacy::proj {
namespace {
namespace blk = instr::shared;     // alias in a moving namespace, naming the split namespace
}
namespace mon {
int Device::send(const blk::Info* i) { return i ? i->v() : 0; }
}
}
int main() { legacy::proj::mon::Device d; legacy::proj::instr::shared::Info i; return d.send(&i) - 1; }
