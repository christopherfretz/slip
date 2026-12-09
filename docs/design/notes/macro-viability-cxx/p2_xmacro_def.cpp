// P2. One .def list read under several definitions (VPIntrinsics.def and
// IntrinsicInst.cpp:432, :524, :543; Verifier.cpp:5439). The namespace
// qualifier is written in each includer's replacement list; the anchor comes
// from the list's argument. The same argument is a name under one definition,
// an enumerator being declared under another, a string under a third.
//
//   -DPRE             everything in `llvm`
//   -DTWOVIEW         `Intrinsic`'s enum stays in `llvm` (a dependency owns
//                     it), the users move to `mason`; nothing edited
//   -DTWOVIEW -DQSITE each includer's qualifier respelled, rooted, in its
//                     replacement list; the .def is not touched
//   -DTWOVIEW -DARGEDIT the .def's arguments respelled instead
#ifdef ARGEDIT
#define DEF "vp_arg_edited.def"
#else
#define DEF "vp.def"
#endif
#if defined(PRE)
#define ROOT llvm
#else
#define ROOT mason
#endif

namespace llvm { namespace Intrinsic {
enum ID : unsigned {
  not_intrinsic = 0,
#define BEGIN_REGISTER_VP_INTRINSIC(VPID, MASKPOS, EVLPOS) VPID,   // declares
#include DEF
};
} }
namespace ROOT {
namespace Intrinsic { inline int vp_add_marker() { return 7; } }   // a second view
namespace Instruction { enum Ops { Add = 13, Sub = 15 }; }
int maskPos(llvm::Intrinsic::ID id);
int opcode(llvm::Intrinsic::ID id);
const char *name(llvm::Intrinsic::ID id);
}
using namespace ROOT;

#if defined(QSITE)
#define Q ::llvm::Intrinsic::
#else
#define Q Intrinsic::
#endif

int ROOT::maskPos(llvm::Intrinsic::ID id) {
  switch (id) {
#if defined(QSITE)
#define BEGIN_REGISTER_VP_INTRINSIC(VPID, MASKPOS, EVLPOS) case ::llvm::Intrinsic::VPID: return MASKPOS;
#else
#define BEGIN_REGISTER_VP_INTRINSIC(VPID, MASKPOS, EVLPOS) case Intrinsic::VPID: return MASKPOS;
#endif
#include DEF
  default: return -1;
  }
}
int ROOT::opcode(llvm::Intrinsic::ID id) {
  switch (id) {
#if defined(QSITE)
#define BEGIN_REGISTER_VP_INTRINSIC(VPID, MASKPOS, EVLPOS) case ::llvm::Intrinsic::VPID:
#else
#define BEGIN_REGISTER_VP_INTRINSIC(VPID, MASKPOS, EVLPOS) case Intrinsic::VPID:
#endif
#define VP_PROPERTY_FUNCTIONAL_OPC(OPC) return Instruction::OPC;
#define END_REGISTER_VP_INTRINSIC(VPID) break;
#include DEF
  default: break;
  }
  return -1;
}
const char *ROOT::name(llvm::Intrinsic::ID id) {
  switch (id) {
#if defined(QSITE)
#define BEGIN_REGISTER_VP_INTRINSIC(VPID, MASKPOS, EVLPOS) case ::llvm::Intrinsic::VPID: return #VPID;
#else
#define BEGIN_REGISTER_VP_INTRINSIC(VPID, MASKPOS, EVLPOS) case Intrinsic::VPID: return #VPID;
#endif
#include DEF
  default: return "";
  }
}
int main() {
  using llvm::Intrinsic::vp_sub;
  return maskPos(vp_sub) == 2 && opcode(vp_sub) == 15 && name(vp_sub)[3] == 's' && name(vp_sub)[0] == 'v' ? 0 : 1;
}
