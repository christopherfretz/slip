#pragma once
namespace legacy { struct N { int n; }; extern "C" constexpr int hv(N); }
#define HV() hv
#define LHV() legacy::hv
