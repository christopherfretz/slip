// Unit with > 2 000 written nodes for the written-tree identity check.
namespace n {

struct S {
  int v = 1;
  int get(int k) const { return (v + k) * 2; }
};

enum E { E0 = 0, E1 = 1, E2 = 2 };

template <class T>
T blend(T a, T b) {
  return (a + b) - a;
}

using Alias = S;

#define BLOCK(N)                                          \
  int fn_##N(int a, int b) {                              \
    int c = (a + b) * (a - b);                            \
    int d = (c == 0) ? (a + 1) : (b + 2);                 \
    S s;                                                  \
    int e = s.get(d) + blend(a, b);                       \
    return (e != 0) ? (e + c) : (d - a);                  \
  }

// Note: plain written functions (outside macros) supply > 2 000 nodes;
// a couple of macro-expanded functions below ensure macro nodes also obey
// the identity invariant.
int f00(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f01(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f02(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f03(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f04(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f05(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f06(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f07(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f08(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f09(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f10(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f11(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f12(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f13(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f14(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f15(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f16(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f17(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f18(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f19(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f20(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f21(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f22(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f23(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f24(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f25(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f26(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f27(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f28(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f29(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f30(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f31(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f32(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f33(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f34(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f35(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f36(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f37(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f38(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f39(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f40(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f41(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f42(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f43(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f44(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f45(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f46(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f47(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f48(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f49(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f50(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f51(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f52(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f53(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f54(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f55(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f56(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f57(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f58(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f59(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f60(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f61(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f62(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f63(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f64(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f65(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f66(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f67(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f68(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f69(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f70(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f71(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f72(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f73(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f74(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f75(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f76(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f77(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f78(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }
int f79(int a, int b) { int c = (a + b) * (a - b); return c ? (a + c) : (b - c); }

BLOCK(0)
BLOCK(1)

int driver(int x) {
  auto lam = [y = x + 1](int z) { return y + z; };
  int arr[2] = {x, x + 1};
  return lam(arr[0]) + f00(x, 1) + fn_0(x, 2);
}

}  // namespace n
