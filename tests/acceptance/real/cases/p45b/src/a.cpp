// p45b: p45 with the weak reference unused.
extern "C" int pthread_key_create(unsigned int *, void (*)(void *));
static __typeof(pthread_key_create) __gthrw___pthread_key_create
    __attribute__((__weakref__("__pthread_key_create"), __copy__(pthread_key_create)));
namespace legacy::proj {
struct Item { int v = 1; };
inline int run() { return Item{}.v; }
}  // namespace legacy::proj
int main() { return legacy::proj::run() == 1 ? 0 : 1; }
