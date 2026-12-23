#pragma once
namespace legacy {
extern "C" int h(int);
class K { int n = 40; friend int h(int); };
}
using legacy::K;
