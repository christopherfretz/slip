#include "base.h"
namespace legacy::proj::greens {
struct Add { Base::Result run() { return Base::OK; } };
DEFINE_HANDLERS(Add)
}
int main() { return legacy::proj::greens::handleAdd(); }
