#ifndef OWN_NON_MI_H
#define OWN_NON_MI_H
#ifdef POST
namespace acme { struct NonMiGuarded { int v; }; }
#else
namespace legacy { struct NonMiGuarded { int v; }; }
#endif
#else
/* non-MI-optimized guard: Kiln enters on the second include and skips the body */
#endif
