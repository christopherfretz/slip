#include <functional>
namespace legacy {
struct S { int n = 3; };
}
int main() { return legacy::S().n; }
