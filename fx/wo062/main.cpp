
namespace grand_t { struct GrandT {}; }
namespace base_t {
template <class T> struct BaseSpec : grand_t::GrandT { T bx; };
}
namespace arg1_t { struct Arg1 {}; }
namespace arg2_t { struct Arg2 {}; }
namespace nbase_t { struct NestedBase {}; }
namespace tpl_t {
template <class T>
struct OuterTpl : base_t::BaseSpec<T> {
    int f;
    enum MemEnum { me = 1 };
    struct Nested : nbase_t::NestedBase {};
    template <class U> struct MemTpl { U u; };
    friend int operator+(OuterTpl a, OuterTpl b) { return a.f + b.f; }
};
struct ConcreteFromTplBase : base_t::BaseSpec<arg1_t::Arg1> {};
template <class T> struct UninstOuter {
    struct UninstNested : nbase_t::NestedBase {};
};
}

tpl_t::OuterTpl<arg1_t::Arg1> outer_spec;
tpl_t::OuterTpl<arg1_t::Arg1>::MemTpl<arg2_t::Arg2> mem_spec;
tpl_t::ConcreteFromTplBase concrete_base;
int tpl_t::OuterTpl<arg1_t::Arg1>::* pm_spec = nullptr;
tpl_t::OuterTpl<arg1_t::Arg1>::MemEnum mem_enum_v;
tpl_t::OuterTpl<arg1_t::Arg1>::Nested inst_nested_v;
tpl_t::UninstOuter<int>::UninstNested* uninst_nested_ptr = nullptr;

int use_spec(tpl_t::OuterTpl<arg1_t::Arg1> a, tpl_t::OuterTpl<arg1_t::Arg1> b) {
    return a + b;
}
