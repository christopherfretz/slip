
namespace base_ns { struct B {}; }
namespace grand_ns { struct Grand {}; }
namespace arg_ns { struct Arg {}; }
namespace tpl_ns { template <class T> struct BaseSpec { T x; }; }
namespace outer_ns {
struct Outer : base_ns::B {
    struct Inner {};
    enum E { e1 = 1 };
    template <class T> struct MemTpl { T x; };
    operator int() const { return 1; }
};
struct DerivedFromSpec : tpl_ns::BaseSpec<arg_ns::Arg> {};
struct Mid : grand_ns::Grand {
    struct MidInner {};
};
struct DerivedFromMid : Mid {};
int operator*(Outer::Inner, Outer) { return 1; }
int operator*(Outer, Outer::Inner) { return 2; }
int operator-(Outer::Inner, Outer) { return 3; }
int operator-(Outer, Outer::Inner) { return 4; }
}
namespace hold_ns { template <template <class> class TT> struct Holder {}; }

outer_ns::Outer::Inner iv;
outer_ns::Outer ov;
void (*fn_io)(outer_ns::Outer::Inner, outer_ns::Outer);
void (*fn_oi)(outer_ns::Outer, outer_ns::Outer::Inner);
outer_ns::DerivedFromSpec ds_v;
tpl_ns::BaseSpec<arg_ns::Arg> bs_v;
outer_ns::Mid::MidInner mi_v;
outer_ns::DerivedFromMid dm_v;
outer_ns::Outer::E oe_v;
hold_ns::Holder<outer_ns::Outer::MemTpl> hm_v;

int use_ops(outer_ns::Outer::Inner i, outer_ns::Outer o) {
    return (i - o) + (o - i) + (i * o) + (o * i);
}
