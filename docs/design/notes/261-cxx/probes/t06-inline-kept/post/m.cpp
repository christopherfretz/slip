#include "d.h"
namespace acme { inline namespace v1 { int mine(int); } int mine(long); }
int u() { return acme::mine(1); }
