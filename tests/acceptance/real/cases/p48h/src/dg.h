#pragma once
namespace legacy::proj::dg {
extern "C" {
    void attach_mem_(int* use);
    int detach_mem_();
}
struct Session { int open(); };
}
