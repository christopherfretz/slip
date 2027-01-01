#include <vend.h>
namespace legacy::proj { inline int one() { return 1 + vend::v(); } }
int main() { return legacy::proj::one() - 1; }
