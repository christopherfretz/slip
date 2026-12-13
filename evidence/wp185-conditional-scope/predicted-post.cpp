namespace acme {
} namespace legacy { inline int keep1() { return 1; }
#ifndef ALT
inline int keep2() { return 2; }
#else
inline int keep2() { return 3; }
namespace shifted {
#endif
} namespace acme { inline int other() { return 0; }
#ifdef ALT
}
#endif
}
#ifndef ALT
int use() { return legacy::keep1() + legacy::keep2() + acme::other(); }
#else
int use() { return legacy::keep1() + legacy::keep2() + legacy::shifted::other(); }
#endif
