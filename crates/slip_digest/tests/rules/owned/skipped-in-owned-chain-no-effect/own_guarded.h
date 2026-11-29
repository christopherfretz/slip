#ifndef OWN_GUARDED_H
#define OWN_GUARDED_H
#ifdef POST
namespace acme { struct OwnedB { int v; }; }
#else
namespace legacy { struct OwnedB { int v; }; }
#endif
#endif
