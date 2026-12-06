namespace mason {
namespace vfs {
int moving() { return 0; }
}} namespace legacy { namespace vfs {
int staying() { return 0; }
}} namespace mason { namespace vfs {
}
using namespace legacy::vfs;
using namespace ::mason::vfs;
} namespace legacy {
int read() { return ::mason::vfs::moving() + ::legacy::vfs::staying(); }
} namespace mason {
int other() { return moving() + ::legacy::vfs::staying(); }
}
int main() { return legacy::read() + mason::other(); }
