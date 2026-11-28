#pragma once
#ifdef POST
namespace acme { struct OnceType { int v; }; }
#else
namespace legacy { struct OnceType { int v; }; }
#endif
