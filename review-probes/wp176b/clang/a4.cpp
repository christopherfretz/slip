namespace bn { struct B {}; }
namespace tn { template <class T> struct H : bn::B {}; }
namespace bn { int f(void*); }
tn::H<int>* hp;
int use_it() { return f(hp); }
