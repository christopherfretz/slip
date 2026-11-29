#pragma once
#ifdef POST
namespace acme { struct OwnedA { int v; }; }
#else
namespace legacy { struct OwnedA { int v; }; }
#endif
