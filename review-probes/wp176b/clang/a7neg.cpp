// S<Holder::M> alone: zb must NOT be associated (Holder is only "the class of which M is a member"; its bases are not)
namespace zb { struct Z {}; }
namespace hn { struct Holder : zb::Z { template <class> struct M {}; }; }
namespace tt { template <template <class> class TT> struct S {}; }
namespace zb { int operator~(tt::S<hn::Holder::M>) { return 3; } }
tt::S<hn::Holder::M> sv;
int use_it() { return ~sv; }
