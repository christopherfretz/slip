namespace bn { struct B {}; }
namespace tn { template <class T> struct H : bn::B {}; }
namespace w2 { template <class T> struct Box {}; }
namespace bn { bool operator==(w2::Box<tn::H<long>*>, w2::Box<tn::H<long>*>) { return true; } }
w2::Box<tn::H<long>*> bx;
bool t = bx == bx;
