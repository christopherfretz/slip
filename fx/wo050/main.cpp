
namespace host_ns {
struct Host {
    template <class T> struct MemTpl { T x; };
};
}
namespace hold_ns {
template <template <class> class TT> struct Holder {};
}
hold_ns::Holder<host_ns::Host::MemTpl> ttp_v;
host_ns::Host::MemTpl<int> spec_v;
