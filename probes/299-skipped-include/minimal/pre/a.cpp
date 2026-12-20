#include "dep.h"
namespace outer {
namespace legacy {
int use() { return dep(); }
}
}
int main() { return outer::legacy::use(); }
