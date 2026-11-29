namespace legacy {
int f();
}
namespace acme = legacy;
using namespace acme;
int g = acme::f();
