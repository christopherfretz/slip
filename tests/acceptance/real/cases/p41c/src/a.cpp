#include "meter.h"
#include <iostream>
#include <iomanip>

namespace legacy::proj::rec {

  using namespace std;

  namespace { double half(double x) { return x / legacy::proj::other::twice(1); } }

  void Meter::add(double v) { sum_ += v; ++n_; }

  void Meter::show() const
  {
      std::cout << setprecision(5) << half(sum_ / n_) << '\n';
  }
}
