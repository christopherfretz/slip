#include "lib.h"
namespace legacy::proj {
int use() { instr::shared::Stamp s{2}; return s.t; }
}
int main() { return legacy::proj::use(); }
