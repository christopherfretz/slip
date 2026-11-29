#ifndef G_MacG
#define G_MacG
#ifdef POST
namespace acme { struct MacG { int v; }; }
#else
namespace legacy { struct MacG { int v; }; }
#endif
#endif
