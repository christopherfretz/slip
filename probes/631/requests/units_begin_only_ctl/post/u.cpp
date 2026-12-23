#include "d.h"
namespace acme{ struct E:B{}; }
using U=decltype(hit(acme::E{},0));
