#pragma once
#include <functional>
namespace legacy::proj::kit {
class Env {
public:
    static int run(std::function<int()> f) { return f(); }
    int value() const { return 0; }
};
}
