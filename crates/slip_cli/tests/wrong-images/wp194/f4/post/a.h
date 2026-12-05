#pragma once
#define BEGIN_NS namespace __attribute__((visibility("hidden"))) acme {
#define END_NS }
BEGIN_NS
int m() { return 1; }
} namespace legacy {
int s() { return 2; }
} namespace acme {
int m2() { return 3; }
END_NS
