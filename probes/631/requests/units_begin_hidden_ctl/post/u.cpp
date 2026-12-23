#include "d.h"
namespace acme{ struct E:B{}; }
using U=decltype(probe(acme::E{}));
