
namespace ns {
enum E { A = 1, B = 2 };
enum class Scoped { X = 1, Y = 2 };
}
int f(ns::E e1, ns::E e2, ns::Scoped s1, ns::Scoped s2, int* arr) {
    int a = e1 + e2;
    int b = ~e1;
    bool c = s1 == s2;
    int d = arr[e1];
    return a + b + (c ? 1 : 0) + d;
}
