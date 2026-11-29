
namespace base_a { struct BaseA {}; }
namespace base_b { struct BaseB {}; }
namespace ord_ns {
struct OrdRes {
    int cmp;
    bool operator<(int z) const { return cmp < z; }
    bool operator>(int z) const { return cmp > z; }
};
bool operator<(int z, OrdRes r) { return z < r.cmp; }
bool operator>(int z, OrdRes r) { return z > r.cmp; }
}
namespace ops_o {
struct Outer : base_a::BaseA {
    int v;
    struct Inner {};
    enum E { e1 = 1 };
    bool operator==(int x) const { return v == x; }
    ord_ns::OrdRes operator<=>(int x) const { return {v - x}; }
};
int operator+(Outer::Inner, Outer) { return 1; }
int operator+(Outer, Outer::Inner) { return 2; }
int operator-(Outer::E, Outer) { return 3; }
int operator-(Outer, Outer::E) { return 4; }
struct D_AB : base_a::BaseA, base_b::BaseB { int x; };
struct D_BA : base_b::BaseB, base_a::BaseA { int x; };
}

int ops_o::D_AB::* pm_ab = nullptr;
int ops_o::D_BA::* pm_ba = nullptr;
ops_o::D_AB v_ab;
ops_o::D_BA v_ba;

int run(ops_o::Outer o, ops_o::Outer::Inner i, ops_o::Outer::E e) {
    int p1 = i + o;
    int p2 = o + i;
    int m1 = e - o;
    int m2 = o - e;
    bool c1 = o < 5;
    bool c2 = 5 < o;
    bool c3 = o > 5;
    bool c4 = 5 > o;
    bool n1 = o != 5;
    bool n2 = 5 != o;
    return p1 + p2 + m1 + m2 + c1 + c2 + c3 + c4 + n1 + n2;
}
