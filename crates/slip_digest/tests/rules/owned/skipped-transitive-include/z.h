#pragma once
#ifdef POST
namespace acme { struct ChainedZ { int v; }; }
#else
namespace legacy { struct ChainedZ { int v; }; }
#endif
