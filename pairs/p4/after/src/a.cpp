#include "lib.h"
namespace acme { namespace proj {
int use() { ::legacy::vend::Key k{3}; return k.k; }     // finds legacy::vend only because the code is inside namespace legacy
} }
int main() { return acme::proj::use(); }
