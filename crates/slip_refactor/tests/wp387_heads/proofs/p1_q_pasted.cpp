// P1. A name whose qualifier is written in a replacement list and whose anchor
// is made by `##` (X86TargetParser.cpp:740, :49, :772). The migration never has
// to write the pasted identifier: it writes the qualifier in front of it.
//
//   -DPRE            everything in `llvm`, as written
//   -DMOVED          everything moved to `mason`, bodies not edited
//   -DMOVED -DQSITE  the body's qualifier respelled (rooted)
//   -DTWOVIEW        the enum stays in `llvm::X86` (what a refusal's pin does
//                    today), its users moved; bodies not edited
//   -DTWOVIEW -DQSITE the bodies' qualifiers respelled (rooted)
#if defined(PRE)
#define ROOT llvm
#define ENUMROOT llvm
#elif defined(MOVED)
#define ROOT mason
#define ENUMROOT mason
#elif defined(TWOVIEW)
#define ROOT mason
#define ENUMROOT llvm
#endif

namespace ENUMROOT { namespace X86 {
enum ProcessorFeatures {
#define X86_FEATURE(ENUM, STR) FEATURE_##ENUM,
#include "x86.def"
  CPU_FEATURE_MAX
};
} }
namespace ROOT { namespace X86 {
unsigned getFeaturePriority(ENUMROOT::X86::ProcessorFeatures F);
int parse(const char *s);
} }

using namespace ROOT;
using namespace ROOT::X86;

// :49  a file-scope user, qualifier `X86::` relative, anchor pasted.
#if defined(QSITE) && defined(TWOVIEW)
#define X86_FEATURE(ENUM, STR) constexpr int Feature##ENUM = {::llvm::X86::FEATURE_##ENUM};
#else
#define X86_FEATURE(ENUM, STR) constexpr int Feature##ENUM = {X86::FEATURE_##ENUM};
#endif
#include "x86.def"

// :740  the old root written in the body, anchor pasted.
int ROOT::X86::parse(const char *s) {
  int r = 0;
#if defined(QSITE) && defined(MOVED)
#define X86_FEATURE_COMPAT(ENUM, STR, PRIORITY) if (s[0] == STR[0]) r += 1 + ::mason::X86::FEATURE_##ENUM;
#elif defined(QSITE) && defined(TWOVIEW)
#define X86_FEATURE_COMPAT(ENUM, STR, PRIORITY) if (s[0] == STR[0]) r += 1 + ::llvm::X86::FEATURE_##ENUM;
#else
#define X86_FEATURE_COMPAT(ENUM, STR, PRIORITY) if (s[0] == STR[0]) r += 1 + llvm::X86::FEATURE_##ENUM;
#endif
#include "x86.def"
  return r;
}

// :772  inside a moved function of `X86`.
unsigned ROOT::X86::getFeaturePriority(ENUMROOT::X86::ProcessorFeatures F) {
  switch (F) {
#if defined(QSITE) && defined(TWOVIEW)
#define X86_FEATURE_COMPAT(ENUM, STR, PRIORITY) case ::llvm::X86::FEATURE_##ENUM: return PRIORITY;
#else
#define X86_FEATURE_COMPAT(ENUM, STR, PRIORITY) case X86::FEATURE_##ENUM: return PRIORITY;
#endif
#include "x86.def"
  default: return 99;
  }
}

int main() {
  int v = FeatureCMOV + 10 * FeatureAVX + 100 * FeatureNF           // 0 + 10 + 200
        + 1000 * X86::parse("avx")                                  // 1000 * 2
        + 10000 * (int)X86::getFeaturePriority(ENUMROOT::X86::FEATURE_AVX); // 120000
  return v == 122210 ? 0 : 1;
}
