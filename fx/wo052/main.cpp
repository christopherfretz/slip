
namespace base_ns { struct B {}; }
namespace outer_ns {
struct Outer : base_ns::B { struct Inner { operator int() const; }; operator int() const; };
int g(Outer::Inner, Outer);
int operator-(Outer::Inner, Outer);
}
outer_ns::Outer::Inner iv;
outer_ns::Outer ov;
int s1 = g(iv, ov);
int s2 = iv - ov;
