
namespace tmpl_ns {
template <class T> struct Box { T x; };
}
namespace arg_ns {
struct Item {};
}
namespace ttp_ns {
template <class> struct Tag {};
}
namespace hold_ns {
template <template <class> class TT> struct Holder {};
}
tmpl_ns::Box<arg_ns::Item> box_v;
hold_ns::Holder<ttp_ns::Tag> hold_v;
