#include "cache.h"
#include <iomanip>
#include <iostream>
namespace legacy::proj::summ {
using namespace std;
using namespace ts::cache;
inline void print(double v) { std::cout << std::setw(width()) << setprecision(5) << v << std::endl; }
}
int main() { legacy::proj::summ::print(1.0); return 0; }
