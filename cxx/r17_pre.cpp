template <class T> constexpr int combine(T) { return 1; }
namespace ext { constexpr int combine(double) { return 0; } }
namespace legacy { using ::ext::combine; inline int h() { return combine(1.0); } struct K { int v; }; }
int main() { return legacy::h() + legacy::K{}.v; }
