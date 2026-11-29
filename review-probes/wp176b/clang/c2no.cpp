namespace bn { struct B {}; }
namespace tn { template <class T> struct H : bn::B {}; template <> struct H<char>; }
namespace bn { int f(void*); }
tn::H<char>* cp;
int u = f(cp);
