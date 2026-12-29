#include "lib.h"
namespace legacy::proj {
using namespace instr::shared;     // namespace named relative to the enclosing from-namespace
int use() { Stamp s{2}; return s.t; }
}
int main() { return legacy::proj::use(); }
