#pragma once
#ifdef POST
namespace acme { struct MacT { int v; }; }
#else
namespace legacy { struct MacT { int v; }; }
#endif
