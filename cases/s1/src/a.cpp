// A lambda stored in std::function, in a function of the namespace that moves. With RTTI, libstdc++'s
// std::function manager emits typeid(<the lambda>), whose name string spells the enclosing function, so the
// string constant changes with the move.
#include <functional>
namespace legacy {
int run(int x) {
    std::function<int(int)> f = [](int v) { return v + 1; };
    return f(x);
}
}
int main() { return legacy::run(1); }
