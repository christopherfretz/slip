#include "k.h"
namespace acme { inline int k() { return 9; } }
int g() { return legacy::k() + acme::k(); }
