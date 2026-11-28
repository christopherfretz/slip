#ifndef OWN_H
#define OWN_H
#ifdef POST
namespace acme { struct Guarded { int v; }; }
#else
namespace legacy { struct Guarded { int v; }; }
#endif
#endif
