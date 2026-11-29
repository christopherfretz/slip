
namespace lib {
inline namespace v1 {
template <class T> struct Wrap { T x; };
}
}
namespace mid {
template <class T> struct Mid { T x; };
}
namespace leaf {
struct Leaf {};
}
lib::Wrap<mid::Mid<leaf::Leaf>> w;
