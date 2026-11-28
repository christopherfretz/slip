#ifndef Y_H
#define Y_H
#ifdef POST
namespace acme { struct TransitiveY { int v; }; }
#else
namespace legacy { struct TransitiveY { int v; }; }
#endif
#endif
