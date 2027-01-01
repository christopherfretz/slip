#include <conv.h>
namespace legacy { namespace proj { namespace cust {
template <class RAW> RAW get(RAW r) { return conv(r); }
} } }
int main() { return (int)legacy::proj::cust::get(0u); }
