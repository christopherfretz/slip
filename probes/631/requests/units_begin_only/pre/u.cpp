#include "d.h"
namespace legacy{ struct E:B{}; }
using U=decltype(hit(legacy::E{},0));
