#include <topic.h>
namespace legacy::proj {
SET_TOPIC("PROJ");
inline int f() { return TOPIC()[0] == 'P' ? 1 : 0; }
}
int main() { return legacy::proj::f() - 1; }
