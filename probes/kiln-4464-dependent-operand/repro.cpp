// Kiln WP-4464 probe: a dependent call through a namespace the relocation
// splits. Relocation: `legacy` => `acme`, except `legacy::support::endian::other`,
// which stays. Reduced from LLVM's lib/BinaryFormat/MsgPackReader.cpp.
namespace legacy {
enum class endianness { big, little };
namespace support {
namespace endian {
template <typename V, endianness E> V read(const void *p) { return *(const V *)p; }
template <typename V> V read(const void *p, endianness) { return *(const V *)p; }
inline int other() { return 0; }
} // namespace endian
} // namespace support
namespace msgpack {
constexpr endianness Endianness = endianness::big;
struct Reader {
  const char *Current;
  template <class T> int readInt();
  int read();
};
} // namespace msgpack
} // namespace legacy

using namespace legacy;
using namespace legacy::support;
using namespace msgpack;

// The row in question: `endian::read` below is dependent (`T`). Kiln records
// REF_DEPENDENT, no `found`, no `entity`, and a definition set (both `read`
// templates). The same call with `char` (in `Reader::read`) has a `found`.
template <class T> int Reader::readInt() {
  return (int)endian::read<T, Endianness>(Current);
}

int Reader::read() {
  return readInt<char>() + endian::other() +
         (int)endian::read<char, Endianness>(Current);
}

int main() {
  char c = 0;
  legacy::msgpack::Reader r{&c};
  return r.read();
}
