#pragma once
#ifdef POST
namespace acme { struct CondY { int v; }; }
#else
namespace legacy { struct CondY { int v; }; }
#endif
