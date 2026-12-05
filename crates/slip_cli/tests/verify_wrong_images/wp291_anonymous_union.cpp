namespace legacy { static union { int au; }; }
namespace client { using namespace legacy; }
int a() { return legacy::au; }
int b() { return client::au; }
