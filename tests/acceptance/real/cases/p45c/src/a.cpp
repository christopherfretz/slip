// p45c: p45b, but the weak reference names a symbol the unit declares.
extern "C" int pthread_key_create(unsigned int *, void (*)(void *));
static __typeof(pthread_key_create) __gthrw_pthread_key_create
    __attribute__((__weakref__("pthread_key_create")));
namespace legacy::proj {
struct Item { int v = 1; };
inline int run() { return Item{}.v; }
}  // namespace legacy::proj
int main() { return legacy::proj::run() == 1 ? 0 : 1; }
