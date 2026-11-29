
#include "types_and_ops.hpp"

namespace hdr_ns {
namespace v1 {
struct ReopenedV1 {};
}
inline namespace v2 {}
}

hdr_ns::OuterH::InnerH ih_v;
hdr_ns::OuterH::MemTpl<hdr_ns::OuterH> mo_v;
hdr_ns::OuterH::MemTpl<int> mi_v;
int hdr_ns::OuterH::* pm_h = nullptr;
int hdr_ns::BoxH<arg_h::ArgH>::* pb_h = nullptr;
hdr_ns::OuterH::E eh_v;
hdr_ns::ReopenedV1 rv1_v;

int run(hdr_ns::OuterH a, hdr_ns::OuterH b, hdr_ns::OuterH::InnerH i, hdr_ns::OuterH::E e) {
    hdr_ns::OuterH c = a + b;
    int d = i - a;
    bool eq = 1 == c;
    bool lt = 2 < c;
    bool neq = c != 3;
    int mul = e * 2;
    int bi = e + hdr_ns::OuterH::e0;
    hdr_ns::OuterH h = hdr_ns::hdr_add(a, b);
    return c.v + d + eq + lt + neq + mul + bi + h.v;
}
