namespace zb { struct Z {}; }
namespace hn { struct Holder : zb::Z { template <class> struct M {}; }; }
namespace tt { template <template <class> class TT> struct S {}; }
namespace zb { int operator*(tt::S<hn::Holder::M>, hn::Holder) { return 3; } }
tt::S<hn::Holder::M> sv; hn::Holder hv;
int use_it() { return sv * hv; }
