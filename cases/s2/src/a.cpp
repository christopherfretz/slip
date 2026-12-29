// Control for s1: a named function object at namespace scope in std::function. typeid(F).name() is "N6legacy1FE",
// a non-local type's name, also in a string constant.
#include <functional>
namespace legacy {
struct F { int operator()(int v) const { return v + 1; } };
int run(int x) {
    std::function<int(int)> f = F{};
    return f(x);
}
}
int main() { return legacy::run(1); }
