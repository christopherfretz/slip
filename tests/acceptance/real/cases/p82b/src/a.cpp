#include <queue.h>
namespace legacy::proj {
int first(const vend::Slot<int>& s) { return s.value; }
}
int main() { legacy::vend::Slot<int> s{1}; return legacy::proj::first(s) - 1; }
