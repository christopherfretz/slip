#pragma once
namespace root {
int keep();
#if !SOME_MACRO
int a1();
} namespace dest {
int a2();
#else
int a1();
} namespace dest {
int a2();
#endif
int tail();
int t2();
}
