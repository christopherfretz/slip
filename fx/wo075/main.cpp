
namespace lib {
struct A { int v; };
bool operator==(A, A) { return true; }
}
#define NSDMI_EQ(x, y) ((x) == (y))
template <class T>
struct Outer {
    T oa{};
    bool oc = (oa == oa);
    bool om = NSDMI_EQ(oa, oa);
    template <class U>
    struct Inner {
        T a{};
        U b{};
        bool c = (a == b);
        bool m = NSDMI_EQ(a, b);
    };
};
Outer<lib::A> o1;
Outer<lib::A>::Inner<lib::A> i1;
