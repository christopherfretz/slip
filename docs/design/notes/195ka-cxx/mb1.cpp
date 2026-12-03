// B shape. pre:
//   #define EN() using ::legacy::D::operator~; using ::legacy::D::any
//   namespace legacy { namespace D { template <class E> E operator~(E e) { return e; } inline bool any() { return true; } }
//                      EN(); enum class F { a }; inline F k() { return ~F::a; } }
//   namespace other { EN(); inline bool z() { return any(); } }        // the macro is also invoked outside the root
#if defined(BODY_EDITED)            // every unit moves; the body token is respelled (tier 2)
#define EN() using ::acme::D::operator~; using ::acme::D::any
#define ROOT acme
#define DROOT acme
#elif defined(FOUND_STAYS)          // interim cure: the units of found(r) are pinned; the body is untouched
#define EN() using ::legacy::D::operator~; using ::legacy::D::any
#define ROOT acme
#define DROOT legacy
#elif defined(FOUND_AND_HOLDER_STAY) // 195-K §2.8 (1) as written: holder pinned too
#define EN() using ::legacy::D::operator~; using ::legacy::D::any
#define ROOT acme
#define DROOT legacy
#define HOLDER_STAYS
#else                               // naive: everything moves, body untouched
#define EN() using ::legacy::D::operator~; using ::legacy::D::any
#define ROOT acme
#define DROOT acme
#endif
namespace DROOT { namespace D { template <class E> E operator~(E e) { return e; } inline bool any() { return true; } } }
#ifdef HOLDER_STAYS
namespace legacy { EN(); }
namespace ROOT { enum class F { a }; inline F k() { return ~F::a; } }
#else
namespace ROOT { EN(); enum class F { a }; inline F k() { return ~F::a; } }
#endif
namespace other { EN(); inline bool z() { return any(); } }
int main() { return other::z() ? 0 : 1; }
