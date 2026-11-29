
namespace en {
enum E { e1 = 1, e2 = 2 };
}
int f(en::E a, en::E b) {
    int s = a + b;
    int t = ~a;
    bool eq = (a == b);
    return s + t + (eq ? 1 : 0);
}
