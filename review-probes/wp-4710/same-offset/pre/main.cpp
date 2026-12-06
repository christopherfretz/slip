namespace legacy {
namespace vfs {
int moving() { return 0; }
int staying() { return 0; }
}
using namespace legacy::vfs;int read() { return moving() + staying(); }
int other() { return moving() + staying(); }
}
int main() { return legacy::read() + legacy::other(); }
