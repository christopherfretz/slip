#ifndef G_UndefT
#define G_UndefT
#ifdef POST
namespace acme { struct UndefT; int g(UndefT*); }
#else
namespace legacy { struct UndefT; int g(UndefT*); }
#endif
#endif
