
namespace {
struct AnonTop { int v; };
AnonTop operator+(AnonTop a, AnonTop b) { return {a.v + b.v}; }
inline namespace anon_v1 {
struct InAnonInl { int v; };
InAnonInl operator-(InAnonInl a, InAnonInl b) { return {a.v - b.v}; }
}
}

namespace named {
namespace {
struct AnonInNamed { int v; };
}
inline namespace inl_sib {}
}

inline namespace top_inl {
struct TopInl { int v; };
TopInl operator*(TopInl a, TopInl b) { return {a.v * b.v}; }
}
struct GlobalS {};

namespace lib {
inline namespace v1 {
inline namespace abi {
struct AbiS { int v; };
AbiS operator/(AbiS a, AbiS b) { return {a.v / b.v}; }
}
}
inline namespace v2 {}
}

AnonTop v_anon_top;
InAnonInl v_in_anon_inl;
named::AnonInNamed v_anon_named;
top_inl::TopInl v_top_inl;
GlobalS v_global;
lib::AbiS v_abi;

int run(AnonTop a, InAnonInl b, top_inl::TopInl c, lib::AbiS d) {
    AnonTop r1 = a + a;
    InAnonInl r2 = b - b;
    top_inl::TopInl r3 = c * c;
    lib::AbiS r4 = d / d;
    return r1.v + r2.v + r3.v + r4.v;
}
