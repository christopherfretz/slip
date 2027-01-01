#pragma once
#include <cstddef>
namespace legacy::proj::rec {
class Meter {
public:
    void add(double v);
    void show() const;
private:
    double sum_ = 0;
    std::size_t n_ = 0;
};
}
