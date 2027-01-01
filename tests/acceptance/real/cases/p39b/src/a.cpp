// p39b: a class of legacy::proj and <mutex>'s std::mutex.
#include <mutex>
namespace legacy::proj {
struct Item { int v = 1; std::mutex m; };
}  // namespace legacy::proj
int main() { legacy::proj::Item i; std::lock_guard<std::mutex> g(i.m); return i.v == 1 ? 0 : 1; }
