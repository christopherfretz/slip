#include "lib.h"
namespace legacy { namespace proj {
int use() { vend::Key k{3}; return k.k; }     // finds legacy::vend only because the code is inside namespace legacy
} }
int main() { return legacy::proj::use(); }
