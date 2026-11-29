
namespace src_ns {
int target = 42;
}
namespace dst_ns {
using src_ns::target;
}
int f() {
    int a = dst_ns::target;
    using src_ns::target;
    int b = target;
    return a + b;
}
