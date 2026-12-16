#define namespace namespace
#undef namespace
struct Opaque;
#define CONVERSIONS(T) \
  inline T *unwrap(Opaque *p) { return reinterpret_cast<T *>(p); } \
  inline Opaque *wrap(const T *p) { return reinterpret_cast<Opaque *>(const_cast<T *>(p)); }
namespace legacy {
struct Buffer {};
CONVERSIONS(Buffer)
int unrelated();
}
