
namespace base_ns { struct B {}; }
namespace outer_ns {
struct Outer : base_ns::B {
    enum E { e0 };
    enum class F { f0 };
    struct Inner { enum G { g0 }; };
};
}
namespace a { struct X {}; }
namespace w { template <class T> struct W { enum H { h0 }; }; }
outer_ns::Outer::E ev;
outer_ns::Outer::F fv;
outer_ns::Outer::Inner::G gv;
outer_ns::Outer ov;
w::W<a::X>::H hv;
w::W<a::X> wv;
