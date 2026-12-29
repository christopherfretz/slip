#include "lib.h"
namespace acme::proj {
using namespace ::legacy::instr::shared;     // namespace named relative to the enclosing from-namespace
int use() { ::legacy::instr::shared::Stamp s{2}; return s.t; }
}
int main() { return acme::proj::use(); }
