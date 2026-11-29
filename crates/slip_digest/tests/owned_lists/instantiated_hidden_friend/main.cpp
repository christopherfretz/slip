#include "s.h"
namespace ns {
S<int> si;
S<double> sd;
bool use() {
    hf(si);
    hf(sd);
    return (si == si) && (sd == sd);
}
}
