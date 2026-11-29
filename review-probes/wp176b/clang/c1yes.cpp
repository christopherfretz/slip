namespace bn { struct B {}; }
namespace tn { template <class T> struct H {}; template <class T> struct H<T*> : bn::B {}; }
namespace bn { int f(void*); }
tn::H<int*>* up;
int u = f(up);
