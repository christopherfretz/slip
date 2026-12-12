namespace legacy {
struct StringRef { int n; };
namespace sys::fs {
enum CreationDisposition { CD_CreateAlways = 2 };
enum OpenFlags { OF_None = 3 };
inline int openFileForWrite(StringRef s, CreationDisposition d, OpenFlags f) {
    return s.n + int(d) + int(f);
}
}
struct TarWriter { static int create(StringRef); };
}
int legacy::TarWriter::create(StringRef s) {
    using namespace sys::fs;
    return openFileForWrite(s, CD_CreateAlways, OF_None);
}
int main() { return legacy::TarWriter::create({4}) - 9; }
