
int global_var = 1;
namespace alpha {
int ns_var = 2;
enum Unscoped { U1 = 1, U2 = U1 + 1 };
enum class Scoped { S1 = 1 };
}
int f() {
    int a = global_var;
    int b = alpha::ns_var;
    int c = alpha::U1;
    int d = alpha::Unscoped::U1;
    auto e = alpha::Scoped::S1;
    return a + b + c + d + (int)e;
}
