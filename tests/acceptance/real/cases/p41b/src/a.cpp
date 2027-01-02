#include "meter.h"
#include <iostream>
#include <iomanip>

namespace legacy::proj::rec {

  using namespace std;

  void Meter::add(double v) { sum_ += v; ++n_; }

  void Meter::show() const
  {
      std::cout << std::setprecision(5) << sum_ / n_ << '\n';
  }
}
