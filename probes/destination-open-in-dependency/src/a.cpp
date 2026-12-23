#include "../dep/dep.h"
namespace target { struct Q { }; }
namespace old { namespace NN { inline int k() { return 7; } } }
int main() { using namespace old::NN; return k(); }
