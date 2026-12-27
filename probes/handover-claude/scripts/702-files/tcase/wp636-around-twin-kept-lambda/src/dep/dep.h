#pragma once
namespace legacy { inline int pick(long) { return 1; } }
#define PICK() pick(0)
namespace acme { namespace ext { inline int z() { return 9; } } }
