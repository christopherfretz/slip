#include "d.h"
namespace legacy{ struct E:B{}; }
using U=decltype(probe(legacy::E{}));
