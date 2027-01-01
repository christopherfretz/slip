// p37c: a member function of a class template of legacy::proj calls legacy's read-only function template convert
// unqualified, with explicit template arguments and a dependent function argument.
#include "vend.h"
namespace legacy::proj {
template <class T> struct Waiter {
    T spun{};
    long ratio() const { return convert<long, T>(spun); }
};
}  // namespace legacy::proj
int main() { return legacy::proj::Waiter<int>{}.ratio() == 0 ? 0 : 1; }
