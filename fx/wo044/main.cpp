
namespace bn { struct B {}; }
namespace tn {
template <class T> struct H : bn::B {};
}
namespace wn {
template <class T> struct EmptyWrap {};
}
tn::H<int>* uninst_ptr;
wn::EmptyWrap<tn::H<double>> uninst_arg;
tn::H<long> inst_val;
