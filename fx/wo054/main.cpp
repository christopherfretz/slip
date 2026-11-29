
namespace base_ns { struct B {}; }
namespace outer_ns {
struct Outer : base_ns::B {
    struct Inner {};
    int x;
    void f(Inner);
};
}
namespace a { struct X {}; }
namespace w { template <class T> struct W { int y; }; }
int outer_ns::Outer::* pm = nullptr;
int outer_ns::Outer::Inner::* pim = nullptr;
void (outer_ns::Outer::* pmf)(outer_ns::Outer::Inner) = nullptr;
int w::W<a::X>::* pw = nullptr;
outer_ns::Outer::Inner iv;
outer_ns::Outer ov;
