#pragma once
#ifdef POST
namespace acme { struct RebuiltKeptOwned { int v; }; }
#else
namespace legacy { struct RebuiltKeptOwned { int v; }; }
#endif
