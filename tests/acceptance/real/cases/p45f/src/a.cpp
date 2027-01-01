// p45f: p45b with the weak reference in a namespace that does not move.
extern "C" int pthread_key_create(unsigned int *, void (*)(void *));
namespace other {
static __typeof(pthread_key_create) wk __attribute__((__weakref__("__pthread_key_create")));
}
namespace legacy::proj {
struct Item { int v = 1; };
inline int run() { return Item{}.v; }
}  // namespace legacy::proj
int main() { return legacy::proj::run() == 1 ? 0 : 1; }
