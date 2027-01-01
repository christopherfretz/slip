#include <vend.h>
#include "pw.h"
namespace legacy::proj::xr {

using namespace legacy;
using namespace legacy::proj::pw;

struct Hd { Pipe p; int get() const { return p.n + vend::v(); } };
}
int main() { return legacy::proj::xr::Hd{}.get() - 1; }
