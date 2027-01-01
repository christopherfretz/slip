#include <queue.h>
namespace legacy::proj {
int first(const Slot<int>& s) { return s.value; }
}
int main() { legacy::Slot<int> s{1}; return legacy::proj::first(s) - 1; }
