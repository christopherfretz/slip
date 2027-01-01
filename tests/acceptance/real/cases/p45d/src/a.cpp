// p45d: an asm label naming a symbol the unit does not declare.
extern "C" int my_key_create(unsigned int *) __asm__("__pthread_key_create");
namespace legacy::proj {
struct Item { int v = 1; };
inline int run() { return Item{}.v; }
}  // namespace legacy::proj
int main() { return legacy::proj::run() == 1 ? 0 : 1; }
