import m;
namespace A = legacy;                // ok
#ifdef HIDDEN
namespace B = hidden;                // error: not visible to an importer
#endif
int x = both::a();
#ifdef B
int y = both::b();                   // error: b is not exported
#endif
