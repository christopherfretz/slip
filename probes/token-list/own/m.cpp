#include "all.h"
namespace legacy { int use0(tok::Kind k); }
int main() { using namespace legacy; return tok::spell(tok::Kind(1)) + use0(tok::Kind(1)); }
