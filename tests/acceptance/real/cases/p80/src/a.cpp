#include "vend.h"
#include "meter.h"
#include <boost/assign/list_of.hpp>
#include <string>
#include <vector>

using namespace std;
using namespace legacy::vend;
using namespace boost::assign;

namespace legacy::proj::rec {

namespace {
const std::vector<std::string> NAMES = list_of("a")("cc");
}

void Meter::add(int v) { Date d; sum_ += v * int(NAMES.size()) + d.d; }

}
