namespace ext { constexpr int h(int) { return 1; } }
constexpr int h(long) { return 2; }
namespace hub { using namespace ::ext; }
namespace legacy {
namespace in {
using namespace ::hub;
template <class T> int f(T t) { return h(t); }
}
inline int g() { return 0; }
}
int main() { return legacy::in::f(1) * 10 + legacy::g(); }
