#include <conv.h>
namespace legacy { namespace proj { namespace cust {
inline unsigned get(unsigned r) { return conv(r); }
} } }
int main() { return (int)legacy::proj::cust::get(0u); }
