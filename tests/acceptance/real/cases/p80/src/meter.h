#pragma once
namespace legacy::proj::rec {
class Meter {
public:
    void add(int v);
    int sum() const { return sum_; }
private:
    int sum_ = 0;
};
}
