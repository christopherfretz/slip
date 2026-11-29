
namespace base_h { struct BaseH {}; }
namespace arg_h { struct ArgH {}; }
namespace hdr_ns {
inline namespace v1 {
struct OuterH : base_h::BaseH {
    int v;
    struct InnerH;
    enum E { e0 = 1 };
    template <class T> struct MemTpl { T x; };
    OuterH operator+(OuterH r) const { return {{}, v + r.v}; }
    bool operator==(int x) const { return v == x; }
    int operator<=>(int x) const { return v - x; }
};
struct OuterH::InnerH : OuterH {};
template <class T> struct BoxH { T x; int y; };
int operator-(OuterH::InnerH, OuterH) { return 1; }
int operator*(OuterH::E, int k) { return k; }
inline OuterH hdr_add(OuterH a, OuterH b) { return a + b; }
}
}
