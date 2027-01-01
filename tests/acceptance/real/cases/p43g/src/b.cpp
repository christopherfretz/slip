#include "other.h"
#include <iomanip>
#include <iostream>
namespace legacy::proj::kit {
using namespace std;
int Pinned::k() const { cout << setw(2) << 1; return 0; }
}
