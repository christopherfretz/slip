#include "lib.h"
namespace acme::proj {
int use() { ::legacy::proj::instr::shared::Stamp s{2}; return s.t; }
}
int main() { return acme::proj::use(); }
