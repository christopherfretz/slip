#pragma once
#ifdef POST
namespace acme { struct RbT { int v; }; }
#else
namespace legacy { struct RbT { int v; }; }
#endif
