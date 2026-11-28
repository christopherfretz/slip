#pragma once
#ifdef POST
namespace acme { struct GenType { int v; }; }
#else
namespace legacy { struct GenType { int v; }; }
#endif
