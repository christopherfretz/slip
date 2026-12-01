#include "common.h"
// rule outer::legacy -> acme ; holder moves; f (outside root) fixed
namespace outer { TagF f(int); }
namespace acme { auto u() { return f(1); } }
