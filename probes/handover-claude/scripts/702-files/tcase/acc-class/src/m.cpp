#include "t.h"
namespace legacy { inline int inside() { return SEND(Arg{2}); } }
int main() { return legacy::inside() * 10 + legacy::beside(); }
