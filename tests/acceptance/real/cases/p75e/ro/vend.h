#pragma once
namespace legacy::vend { struct Date { int d = 0; }; }
#define WRITE_SYNC() __asm__ volatile ("" : : : "memory")
