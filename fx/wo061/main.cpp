
namespace base_m { struct BaseM {}; }
#define DECL_OP_TYPE(NS, NAME, BASE) \
namespace NS { \
struct NAME : BASE { \
    int v; \
    enum E { e1 = 1 }; \
    NAME operator+(NAME r) const { return {{}, v + r.v}; } \
    bool operator==(int x) const { return v == x; } \
    int operator<=>(int x) const { return v - x; } \
}; \
NAME operator,(NAME a, int b) { return {{}, a.v + b}; } \
}

DECL_OP_TYPE(mac_ns, MacS, base_m::BaseM)

#define M_ADD(x, y) ((x) + (y))
#define M_EQ(x, y) ((x) == (y))
#define M_NEQ(x, y) ((x) != (y))
#define M_LT(x, y) ((x) < (y))
#define M_APPLY(x, op, y) ((x) op (y))
#define OP_COMMA ,
#define M_CAST_COMMA(m) (void)(m, 4)
#define M_CAST_COMMA2(m, n) (void)(m, n)
#define TWO_CAST_COMMAS(m) ((void)(m, 4), (void)(m, 5))

int mac_ns::MacS::* pm_mac = nullptr;
mac_ns::MacS::E em_mac;

int run(mac_ns::MacS a, mac_ns::MacS b, mac_ns::MacS::E e) {
    mac_ns::MacS c = M_ADD(a, b);
    mac_ns::MacS d = M_APPLY(a, +, b);
    bool eq = M_EQ(1, c);
    bool neq = M_NEQ(c, 1);
    bool lt1 = M_LT(2, c);
    bool lt2 = M_APPLY(2, <, c);
    M_CAST_COMMA(a);
    M_CAST_COMMA2(a, 4);
    TWO_CAST_COMMAS(a);
    (void)(a OP_COMMA 4);
    (void)((a, 4), 5);
    int bi = M_ADD(e, mac_ns::MacS::e1);
    return c.v + d.v + eq + neq + lt1 + lt2 + bi;
}
