# Tool F6 Plan 2 (`jr=5`, `mr=2`, `vr=9223372036854775812`) — Three Non-Parsing Readers

- Tool binary: `wip/tool-f6` @ `9fdc3f7c56bf2ecd9d5dd65320409116eb67ec95`
- Plan 2 overlay: `d14998b8d23112cb0678e2e62d37e4e235e1e5191029adb131ceecdca0617d47`
- Policy: `moves clang::PreprocessedEntity` (1 line)

## 1. First 10 Diagnostics per Reader (Plan 2, `jr=5`, `vr=9223372036854775812`)

### `src/clang/lib/Basic/IdentifierTable.cpp` (observer `e83a41a552e1`)

_Shard sections: ['binding', 'counters', 'header', 'inputs', 'outcome']_
Total diagnostic refutations in `jr=5`: `330`. First 10:

1. blame=`unedited` msg=`use of undeclared identifier 'tok'` sites=['src/clang/lib/Basic/IdentifierTable.cpp:336:8', 'build/tools/clang/include/clang/Basic/RegularKeywordAttrInfo.inc:10:1']
2. blame=`unedited` msg=`use of undeclared identifier 'tok'` sites=['src/clang/lib/Basic/IdentifierTable.cpp:336:8', 'build/tools/clang/include/clang/Basic/RegularKeywordAttrInfo.inc:11:1']
3. blame=`unedited` msg=`use of undeclared identifier 'tok'` sites=['src/clang/lib/Basic/IdentifierTable.cpp:336:8', 'build/tools/clang/include/clang/Basic/RegularKeywordAttrInfo.inc:12:1']
4. blame=`unedited` msg=`use of undeclared identifier 'tok'` sites=['src/clang/lib/Basic/IdentifierTable.cpp:336:8', 'build/tools/clang/include/clang/Basic/RegularKeywordAttrInfo.inc:13:1']
5. blame=`unedited` msg=`use of undeclared identifier 'tok'` sites=['src/clang/lib/Basic/IdentifierTable.cpp:336:8', 'build/tools/clang/include/clang/Basic/RegularKeywordAttrInfo.inc:14:1']
6. blame=`unedited` msg=`use of undeclared identifier 'tok'` sites=['src/clang/lib/Basic/IdentifierTable.cpp:336:8', 'build/tools/clang/include/clang/Basic/RegularKeywordAttrInfo.inc:15:1']
7. blame=`unedited` msg=`use of undeclared identifier 'tok'` sites=['src/clang/lib/Basic/IdentifierTable.cpp:336:8', 'build/tools/clang/include/clang/Basic/RegularKeywordAttrInfo.inc:16:1']
8. blame=`unedited` msg=`use of undeclared identifier 'tok'` sites=['src/clang/lib/Basic/IdentifierTable.cpp:336:8', 'build/tools/clang/include/clang/Basic/RegularKeywordAttrInfo.inc:17:1']
9. blame=`unedited` msg=`use of undeclared identifier 'tok'` sites=['src/clang/lib/Basic/IdentifierTable.cpp:336:8', 'src/clang/include/clang/Basic/OpenCLImageTypes.def:44:1']
10. blame=`unedited` msg=`use of undeclared identifier 'tok'` sites=['src/clang/lib/Basic/IdentifierTable.cpp:336:8', 'src/clang/include/clang/Basic/OpenCLImageTypes.def:45:1']

### `src/clang/lib/Lex/PPMacroExpansion.cpp` (observer `2d05983dd798`)

_Shard sections: ['binding', 'counters', 'header', 'inputs', 'outcome']_
Total diagnostic refutations in `jr=5`: `15`. First 10:

1. blame=`unedited` msg=`use of undeclared identifier 'tok'` sites=['src/clang/lib/Lex/PPMacroExpansion.cpp:1611:8', 'src/clang/include/clang/Basic/TokenKinds.def:469:1']
2. blame=`unedited` msg=`use of undeclared identifier 'tok'` sites=['src/clang/lib/Lex/PPMacroExpansion.cpp:1611:8', 'src/clang/include/clang/Basic/TokenKinds.def:495:1']
3. blame=`unedited` msg=`use of undeclared identifier 'tok'` sites=['src/clang/lib/Lex/PPMacroExpansion.cpp:1611:8', 'src/clang/include/clang/Basic/TokenKinds.def:500:1']
4. blame=`unedited` msg=`use of undeclared identifier 'tok'` sites=['src/clang/lib/Lex/PPMacroExpansion.cpp:1611:8', 'src/clang/include/clang/Basic/TokenKinds.def:518:1']
5. blame=`unedited` msg=`use of undeclared identifier 'tok'` sites=['src/clang/lib/Lex/PPMacroExpansion.cpp:1611:8', 'src/clang/include/clang/Basic/TokenKinds.def:520:1']
6. blame=`unedited` msg=`use of undeclared identifier 'tok'` sites=['src/clang/lib/Lex/PPMacroExpansion.cpp:1611:8', 'src/clang/include/clang/Basic/TokenKinds.def:532:1']
7. blame=`unedited` msg=`use of undeclared identifier 'tok'` sites=['src/clang/lib/Lex/PPMacroExpansion.cpp:1611:8', 'src/clang/include/clang/Basic/TokenKinds.def:538:1']
8. blame=`unedited` msg=`use of undeclared identifier 'tok'` sites=['src/clang/lib/Lex/PPMacroExpansion.cpp:1611:8', 'src/clang/include/clang/Basic/TokenKinds.def:539:1']
9. blame=`unedited` msg=`use of undeclared identifier 'tok'` sites=['src/clang/lib/Lex/PPMacroExpansion.cpp:1611:8', 'src/clang/include/clang/Basic/TokenKinds.def:552:1']
10. blame=`unedited` msg=`use of undeclared identifier 'tok'` sites=['src/clang/lib/Lex/PPMacroExpansion.cpp:1611:8', 'src/clang/include/clang/Basic/TokenKinds.def:553:1']

### `src/clang/unittests/Basic/DiagnosticTest.cpp` (observer `4a698088924e`)

_Shard sections: ['binding', 'counters', 'header', 'inputs', 'outcome']_
Total diagnostic refutations in `jr=5`: `2`. First 10:

1. blame=`edited` msg=`no type named 'DiagnosticsTestHelper' in namespace 'llvm'` sites=['src/clang/unittests/Basic/DiagnosticTest.cpp:105:11', 'src/clang/unittests/Basic/DiagnosticTest.cpp:105:3']
2. blame=`unedited` msg=`use of undeclared identifier 'clang'` sites=['src/clang/unittests/Basic/DiagnosticTest.cpp:19:6']

## 2. Image Diffs (Plan 2 `jr=5`, overlay `d14998b8d231`)

### `src/clang/include/clang/Basic/TokenKinds.h`

```diff
--- a/src/clang/include/clang/Basic/TokenKinds.h
+++ b/src/clang/include/clang/Basic/TokenKinds.h
@@ -17,7 +17,7 @@
 #include "llvm/ADT/DenseMapInfo.h"
 #include "llvm/Support/Compiler.h"
 
-namespace clang {
+namespace llvm {
 
 namespace tok {
 
@@ -118,18 +118,18 @@
 } // end namespace clang
 
 namespace llvm {
-template <> struct DenseMapInfo<clang::tok::PPKeywordKind> {
-  static inline clang::tok::PPKeywordKind getEmptyKey() {
-    return clang::tok::PPKeywordKind::pp_not_keyword;
+template <> struct DenseMapInfo<llvm::tok::PPKeywordKind> {
+  static inline llvm::tok::PPKeywordKind getEmptyKey() {
+    return llvm::tok::PPKeywordKind::pp_not_keyword;
   }
-  static inline clang::tok::PPKeywordKind getTombstoneKey() {
-    return clang::tok::PPKeywordKind::NUM_PP_KEYWORDS;
+  static inline llvm::tok::PPKeywordKind getTombstoneKey() {
+    return llvm::tok::PPKeywordKind::NUM_PP_KEYWORDS;
   }
-  static unsigned getHashValue(const clang::tok::PPKeywordKind &Val) {
+  static unsigned getHashValue(const llvm::tok::PPKeywordKind &Val) {
     return static_cast<unsigned>(Val);
   }
-  static bool isEqual(const clang::tok::PPKeywordKind &LHS,
-                      const clang::tok::PPKeywordKind &RHS) {
+  static bool isEqual(const llvm::tok::PPKeywordKind &LHS,
+                      const llvm::tok::PPKeywordKind &RHS) {
     return LHS == RHS;
   }
 };
```

### `src/clang/include/clang/Basic/TokenKinds.def`

_Not in overlay (unchanged)._

### `src/clang/lib/Basic/IdentifierTable.cpp`

```diff
--- a/src/clang/lib/Basic/IdentifierTable.cpp
+++ b/src/clang/lib/Basic/IdentifierTable.cpp
@@ -36,37 +36,37 @@
 // A check to make sure the ObjCOrBuiltinID has sufficient room to store the
 // largest possible target/aux-target combination. If we exceed this, we likely
 // need to just change the ObjCOrBuiltinIDBits value in IdentifierTable.h.
-static_assert(2 * LargestBuiltinID < (2 << (InterestingIdentifierBits - 1)),
+static_assert(2 * ::llvm::LargestBuiltinID < (2 << (::llvm::InterestingIdentifierBits - 1)),
               "Insufficient ObjCOrBuiltinID Bits");
 
 //===----------------------------------------------------------------------===//
 // IdentifierTable Implementation
 //===----------------------------------------------------------------------===//
 
-IdentifierIterator::~IdentifierIterator() = default;
-
-IdentifierInfoLookup::~IdentifierInfoLookup() = default;
+::llvm::IdentifierIterator::~IdentifierIterator() = default;
+
+::llvm::IdentifierInfoLookup::~IdentifierInfoLookup() = default;
 
 namespace {
 
 /// A simple identifier lookup iterator that represents an
 /// empty sequence of identifiers.
-class EmptyLookupIterator : public IdentifierIterator {
+class EmptyLookupIterator : public ::llvm::IdentifierIterator {
 public:
-  StringRef Next() override { return StringRef(); }
+  ::llvm::StringRef Next() override { return ::llvm::StringRef(); }
 };
 
 } // namespace
 
-IdentifierIterator *IdentifierInfoLookup::getIdentifiers() {
+::llvm::IdentifierIterator *llvm::IdentifierInfoLookup::getIdentifiers() {
   return new EmptyLookupIterator();
 }
 
-IdentifierTable::IdentifierTable(IdentifierInfoLookup *ExternalLookup)
+::llvm::IdentifierTable::IdentifierTable(IdentifierInfoLookup *ExternalLookup)
     : HashTable(8192), // Start with space for 8K identifiers.
       ExternalLookup(ExternalLookup) {}
 
-IdentifierTable::IdentifierTable(const LangOptions &LangOpts,
+::llvm::IdentifierTable::IdentifierTable(const LangOptions &LangOpts,
                                  IdentifierInfoLookup *ExternalLookup)
     : IdentifierTable(ExternalLookup) {
   // Populate the identifier table with info about keywords for the current
@@ -133,7 +133,7 @@
 // 'future' versions, or extensions. Returns 'unknown' unless this is KNOWN to
 // be disabled, and the calling function makes it 'disabled' if no other flag
 // changes it. This is necessary for the KEYNOCXX and KEYNOOPENCL flags.
-static KeywordStatus getKeywordStatusHelper(const LangOptions &LangOpts,
+static KeywordStatus getKeywordStatusHelper(const ::llvm::LangOptions &LangOpts,
                                             TokenKey Flag) {
   // Flag is a single bit version of TokenKey (that is, not
   // KEYALL/KEYALLCXX/etc), so we can check with == throughout this function.
@@ -220,7 +220,7 @@
 
 /// Translates flags as specified in TokenKinds.def into keyword status
 /// in the given language standard.
-static KeywordStatus getKeywordStatus(const LangOptions &LangOpts,
+static KeywordStatus getKeywordStatus(const ::llvm::LangOptions &LangOpts,
                                       unsigned Flags) {
   // KEYALL means always enabled, so special case this one.
   if (Flags == KEYALL) return KS_Enabled;
@@ -228,7 +228,7 @@
   // disable based on certain conditions.
   if (LangOpts.OpenCL && (Flags & KEYNOOPENCL)) return KS_Disabled;
   if (LangOpts.MSVCCompat && (Flags & KEYNOMS18) &&
-      !LangOpts.isCompatibleWithMSVC(LangOptions::MSVC2015))
+      !LangOpts.isCompatibleWithMSVC(::llvm::LangOptions::MSVC2015))
     return KS_Disabled;
 
   KeywordStatus CurStatus = KS_Unknown;
@@ -249,50 +249,50 @@
 /// AddKeyword - This method is used to associate a token ID with specific
 /// identifiers because they are language keywords.  This causes the lexer to
 /// automatically map matching identifiers to specialized token codes.
-static void AddKeyword(StringRef Keyword,
-                       tok::TokenKind TokenCode, unsigned Flags,
-                       const LangOptions &LangOpts, IdentifierTable &Table) {
+static void AddKeyword(::llvm::StringRef Keyword,
+                       ::llvm::tok::TokenKind TokenCode, unsigned Flags,
+                       const ::llvm::LangOptions &LangOpts, ::llvm::IdentifierTable &Table) {
   KeywordStatus AddResult = getKeywordStatus(LangOpts, Flags);
 
   // Don't add this keyword if disabled in this language.
   if (AddResult == KS_Disabled) return;
 
-  IdentifierInfo &Info =
-      Table.get(Keyword, AddResult == KS_Future ? tok::identifier : TokenCode);
+  ::llvm::IdentifierInfo &Info =
+      Table.get(Keyword, AddResult == KS_Future ? ::llvm::tok::identifier : TokenCode);
   Info.setIsExtensionToken(AddResult == KS_Extension);
   Info.setIsFutureCompatKeyword(AddResult == KS_Future);
 }
 
 /// AddCXXOperatorKeyword - Register a C++ operator keyword alternative
 /// representations.
-static void AddCXXOperatorKeyword(StringRef Keyword,
-                                  tok::TokenKind TokenCode,
-                                  IdentifierTable &Table) {
-  IdentifierInfo &Info = Table.get(Keyword, TokenCode);
+static void AddCXXOperatorKeyword(::llvm::StringRef Keyword,
+                                  ::llvm::tok::TokenKind TokenCode,
+                                  ::llvm::IdentifierTable &Table) {
+  ::llvm::IdentifierInfo &Info = Table.get(Keyword, TokenCode);
   Info.setIsCPlusPlusOperatorKeyword();
 }
 
 /// AddObjCKeyword - Register an Objective-C \@keyword like "class" "selector"
 /// or "property".
-static void AddObjCKeyword(StringRef Name,
-                           tok::ObjCKeywordKind ObjCID,
-                           IdentifierTable &Table) {
+static void AddObjCKeyword(::llvm::StringRef Name,
+                           ::llvm::tok::ObjCKeywordKind ObjCID,
+                           ::llvm::IdentifierTable &Table) {
   Table.get(Name).setObjCKeywordID(ObjCID);
 }
 
-static void AddNotableIdentifier(StringRef Name,
-                                 tok::NotableIdentifierKind BTID,
-                                 IdentifierTable &Table) {
+static void AddNotableIdentifier(::llvm::StringRef Name,
+                                 ::llvm::tok::NotableIdentifierKind BTID,
+                                 ::llvm::IdentifierTable &Table) {
   // Don't add 'not_notable' identifier.
-  if (BTID != tok::not_notable) {
-    IdentifierInfo &Info = Table.get(Name, tok::identifier);
+  if (BTID != ::llvm::tok::not_notable) {
+    ::llvm::IdentifierInfo &Info = Table.get(Name, ::llvm::tok::identifier);
     Info.setNotableIdentifierID(BTID);
   }
 }
 
 /// AddKeywords - Add all keywords to the symbol table.
 ///
-void IdentifierTable::AddKeywords(const LangOptions &LangOpts) {
+void llvm::IdentifierTable::AddKeywords(const LangOptions &LangOpts) {
   // Add keywords and tokens for the current language.
 #define KEYWORD(NAME, FLAGS) \
   AddKeyword(StringRef(#NAME), tok::kw_ ## NAME,  \
@@ -329,8 +329,8 @@
 /// Checks if the specified token kind represents a keyword in the
 /// specified language.
 /// \returns Status of the keyword in the language.
-static KeywordStatus getTokenKwStatus(const LangOptions &LangOpts,
-                                      tok::TokenKind K) {
+static KeywordStatus getTokenKwStatus(const ::llvm::LangOptions &LangOpts,
+                                      ::llvm::tok::TokenKind K) {
   switch (K) {
 #define KEYWORD(NAME, FLAGS) \
   case tok::kw_##NAME: return getKeywordStatus(LangOpts, FLAGS);
@@ -341,7 +341,7 @@
 
 /// Returns true if the identifier represents a keyword in the
 /// specified language.
-bool IdentifierInfo::isKeyword(const LangOptions &LangOpts) const {
+bool ::llvm::IdentifierInfo::isKeyword(const LangOptions &LangOpts) const {
   switch (getTokenKwStatus(LangOpts, getTokenID())) {
   case KS_Enabled:
   case KS_Extension:
@@ -353,7 +353,7 @@
 
 /// Returns true if the identifier represents a C++ keyword in the
 /// specified language.
-bool IdentifierInfo::isCPlusPlusKeyword(const LangOptions &LangOpts) const {
+bool ::llvm::IdentifierInfo::isCPlusPlusKeyword(const LangOptions &LangOpts) const {
   if (!LangOpts.CPlusPlus || !isKeyword(LangOpts))
     return false;
   // This is a C++ keyword if this identifier is not a keyword when checked
@@ -365,8 +365,8 @@
   return !isKeyword(LangOptsNoCPP);
 }
 
-ReservedIdentifierStatus
-IdentifierInfo::isReserved(const LangOptions &LangOpts) const {
+::llvm::ReservedIdentifierStatus
+llvm::IdentifierInfo::isReserved(const LangOptions &LangOpts) const {
   StringRef Name = getName();
 
   // '_' is a reserved identifier, but its use is so common (e.g. to store
@@ -398,8 +398,8 @@
   return ReservedIdentifierStatus::NotReserved;
 }
 
-ReservedLiteralSuffixIdStatus
-IdentifierInfo::isReservedLiteralSuffixId() const {
+::llvm::ReservedLiteralSuffixIdStatus
+llvm::IdentifierInfo::isReservedLiteralSuffixId() const {
   StringRef Name = getName();
 
   if (Name[0] != '_')
@@ -411,7 +411,7 @@
   return ReservedLiteralSuffixIdStatus::NotReserved;
 }
 
-StringRef IdentifierInfo::deuglifiedName() const {
+::llvm::StringRef llvm::IdentifierInfo::deuglifiedName() const {
   StringRef Name = getName();
   if (Name.size() >= 2 && Name.front() == '_' &&
       (Name[1] == '_' || (Name[1] >= 'A' && Name[1] <= 'Z')))
@@ -419,7 +419,7 @@
   return Name;
 }
 
-tok::PPKeywordKind IdentifierInfo::getPPKeywordID() const {
+::llvm::tok::PPKeywordKind llvm::IdentifierInfo::getPPKeywordID() const {
   // We use a perfect hash function here involving the length of the keyword,
   // the first and third character.  For preprocessor ID's there are no
   // collisions (if there were, the switch below would complain about duplicate
@@ -479,7 +479,7 @@
 
 /// PrintStats - Print statistics about how well the identifier table is doing
 /// at hashing identifiers.
-void IdentifierTable::PrintStats() const {
+void ::llvm::IdentifierTable::PrintStats() const {
   unsigned NumBuckets = HashTable.getNumBuckets();
   unsigned NumIdentifiers = HashTable.getNumItems();
   unsigned NumEmptyBuckets = NumBuckets-NumIdentifiers;
@@ -512,11 +512,11 @@
 // SelectorTable Implementation
 //===----------------------------------------------------------------------===//
 
-unsigned llvm::DenseMapInfo<clang::Selector>::getHashValue(clang::Selector S) {
+unsigned llvm::DenseMapInfo<llvm::Selector>::getHashValue(llvm::Selector S) {
   return DenseMapInfo<void*>::getHashValue(S.getAsOpaquePtr());
 }
 
-bool Selector::isKeywordSelector(ArrayRef<StringRef> Names) const {
+bool llvm::Selector::isKeywordSelector(ArrayRef<StringRef> Names) const {
   assert(!Names.empty() && "must have >= 1 selector slots");
   if (getNumArgs() != Names.size())
     return false;
@@ -527,11 +527,11 @@
   return true;
 }
 
-bool Selector::isUnarySelector(StringRef Name) const {
+bool llvm::Selector::isUnarySelector(StringRef Name) const {
   return isUnarySelector() && getNameForSlot(0) == Name;
 }
 
-unsigned Selector::getNumArgs() const {
+unsigned ::llvm::Selector::getNumArgs() const {
   unsigned IIF = getIdentifierInfoFlag();
   if (IIF <= ZeroArg)
     return 0;
@@ -542,8 +542,8 @@
   return SI->getNumArgs();
 }
 
-const IdentifierInfo *
-Selector::getIdentifierInfoForSlot(unsigned argIndex) const {
+const ::llvm::IdentifierInfo *
+::llvm::Selector::getIdentifierInfoForSlot(unsigned argIndex) const {
   if (getIdentifierInfoFlag() < MultiArg) {
     assert(argIndex == 0 && "illegal keyword index");
     return getAsIdentifierInfo();
@@ -554,12 +554,12 @@
   return SI->getIdentifierInfoForSlot(argIndex);
 }
 
-StringRef Selector::getNameForSlot(unsigned int argIndex) const {
+::llvm::StringRef llvm::Selector::getNameForSlot(unsigned int argIndex) const {
   const IdentifierInfo *II = getIdentifierInfoForSlot(argIndex);
   return II ? II->getName() : StringRef();
 }
 
-std::string MultiKeywordSelector::getName() const {
+std::string llvm::MultiKeywordSelector::getName() const {
   SmallString<256> Str;
   llvm::raw_svector_ostream OS(Str);
   for (keyword_iterator I = keyword_begin(), E = keyword_end(); I != E; ++I) {
@@ -571,7 +571,7 @@
   return std::string(OS.str());
 }
 
-std::string Selector::getAsString() const {
+std::string llvm::Selector::getAsString() const {
   if (isNull())
     return "<null selector>";
 
@@ -594,22 +594,22 @@
   return getMultiKeywordSelector()->getName();
 }
 
-void Selector::print(llvm::raw_ostream &OS) const {
+void llvm::Selector::print(llvm::raw_ostream &OS) const {
   OS << getAsString();
 }
 
-LLVM_DUMP_METHOD void Selector::dump() const { print(llvm::errs()); }
+LLVM_DUMP_METHOD void ::llvm::Selector::dump() const { print(llvm::errs()); }
 
 /// Interpreting the given string using the normal CamelCase
 /// conventions, determine whether the given string starts with the
 /// given "word", which is assumed to end in a lowercase letter.
-static bool startsWithWord(StringRef name, StringRef word) {
+static bool startsWithWord(::llvm::StringRef name, ::llvm::StringRef word) {
   if (name.size() < word.size()) return false;
-  return ((name.size() == word.size() || !isLowercase(name[word.size()])) &&
+  return ((name.size() == word.size() || !::llvm::isLowercase(name[word.size()])) &&
           name.starts_with(word));
 }
 
-ObjCMethodFamily Selector::getMethodFamilyImpl(Selector sel) {
+::llvm::ObjCMethodFamily llvm::Selector::getMethodFamilyImpl(Selector sel) {
   const IdentifierInfo *first = sel.getIdentifierInfoForSlot(0);
   if (!first) return OMF_None;
 
@@ -656,7 +656,7 @@
   return OMF_None;
 }
 
-ObjCInstanceTypeFamily Selector::getInstTypeMethodFamily(Selector sel) {
+::llvm::ObjCInstanceTypeFamily llvm::Selector::getInstTypeMethodFamily(Selector sel) {
   const IdentifierInfo *first = sel.getIdentifierInfoForSlot(0);
   if (!first) return OIT_None;
 
@@ -684,7 +684,7 @@
   return OIT_None;
 }
 
-ObjCStringFormatFamily Selector::getStringFormatFamilyImpl(Selector sel) {
+::llvm::ObjCStringFormatFamily llvm::Selector::getStringFormatFamilyImpl(Selector sel) {
   const IdentifierInfo *first = sel.getIdentifierInfoForSlot(0);
   if (!first) return SFF_None;
 
@@ -714,7 +714,7 @@
 namespace {
 
 struct SelectorTableImpl {
-  llvm::FoldingSet<MultiKeywordSelector> Table;
+  llvm::FoldingSet<::llvm::MultiKeywordSelector> Table;
   llvm::BumpPtrAllocator Allocator;
 };
 
@@ -724,16 +724,16 @@
   return *static_cast<SelectorTableImpl*>(P);
 }
 
-SmallString<64>
-SelectorTable::constructSetterName(StringRef Name) {
+::llvm::SmallString<64>
+llvm::SelectorTable::constructSetterName(StringRef Name) {
   SmallString<64> SetterName("set");
   SetterName += Name;
   SetterName[3] = toUppercase(SetterName[3]);
   return SetterName;
 }
 
-Selector
-SelectorTable::constructSetterSelector(IdentifierTable &Idents,
+::llvm::Selector
+llvm::SelectorTable::constructSetterSelector(IdentifierTable &Idents,
                                        SelectorTable &SelTable,
                                        const IdentifierInfo *Name) {
   IdentifierInfo *SetterName =
@@ -741,18 +741,18 @@
   return SelTable.getUnarySelector(SetterName);
 }
 
-std::string SelectorTable::getPropertyNameFromSetterSelector(Selector Sel) {
+std::string llvm::SelectorTable::getPropertyNameFromSetterSelector(Selector Sel) {
   StringRef Name = Sel.getNameForSlot(0);
   assert(Name.starts_with("set") && "invalid setter name");
   return (Twine(toLowercase(Name[3])) + Name.drop_front(4)).str();
 }
 
-size_t SelectorTable::getTotalMemory() const {
+size_t llvm::SelectorTable::getTotalMemory() const {
   SelectorTableImpl &SelTabImpl = getSelectorTableImpl(Impl);
   return SelTabImpl.Allocator.getTotalMemory();
 }
 
-Selector SelectorTable::getSelector(unsigned nKeys,
+::llvm::Selector llvm::SelectorTable::getSelector(unsigned nKeys,
                                     const IdentifierInfo **IIV) {
   if (nKeys < 2)
     return Selector(IIV[0], nKeys);
@@ -779,15 +779,15 @@
   return Selector(SI);
 }
 
-SelectorTable::SelectorTable() {
+llvm::SelectorTable::SelectorTable() {
   Impl = new SelectorTableImpl();
 }
 
-SelectorTable::~SelectorTable() {
+llvm::SelectorTable::~SelectorTable() {
   delete &getSelectorTableImpl(Impl);
 }
 
-const char *clang::getOperatorSpelling(OverloadedOperatorKind Operator) {
+const char *llvm::getOperatorSpelling(OverloadedOperatorKind Operator) {
   switch (Operator) {
   case OO_None:
   case NUM_OVERLOADED_OPERATORS:
@@ -801,7 +801,7 @@
   llvm_unreachable("Invalid OverloadedOperatorKind!");
 }
 
-StringRef clang::getNullabilitySpelling(NullabilityKind kind,
+::llvm::StringRef llvm::getNullabilitySpelling(NullabilityKind kind,
                                         bool isContextSensitive) {
   switch (kind) {
   case NullabilityKind::NonNull:
@@ -821,7 +821,7 @@
   llvm_unreachable("Unknown nullability kind.");
 }
 
-llvm::raw_ostream &clang::operator<<(llvm::raw_ostream &OS,
+llvm::raw_ostream &llvm::operator<<(llvm::raw_ostream &OS,
                                      NullabilityKind NK) {
   switch (NK) {
   case NullabilityKind::NonNull:
@@ -836,8 +836,8 @@
   llvm_unreachable("Unknown nullability kind.");
 }
 
-diag::kind
-IdentifierTable::getFutureCompatDiagKind(const IdentifierInfo &II,
+::llvm::diag::kind
+llvm::IdentifierTable::getFutureCompatDiagKind(const IdentifierInfo &II,
                                          const LangOptions &LangOpts) {
   assert(II.isFutureCompatKeyword() && "diagnostic should not be needed");
 
```

### `src/clang/lib/Lex/PPMacroExpansion.cpp`

```diff
--- a/src/clang/lib/Lex/PPMacroExpansion.cpp
+++ b/src/clang/lib/Lex/PPMacroExpansion.cpp
@@ -59,8 +59,8 @@
 
 using namespace clang;
 
-MacroDirective *
-Preprocessor::getLocalMacroDirectiveHistory(const IdentifierInfo *II) const {
+::llvm::MacroDirective *
+::llvm::Preprocessor::getLocalMacroDirectiveHistory(const IdentifierInfo *II) const {
   if (!II->hadMacroDefinition())
     return nullptr;
   auto Pos = CurSubmoduleState->Macros.find(II);
@@ -68,7 +68,7 @@
                                                 : Pos->second.getLatest();
 }
 
-void Preprocessor::appendMacroDirective(IdentifierInfo *II, MacroDirective *MD){
+void ::llvm::Preprocessor::appendMacroDirective(IdentifierInfo *II, MacroDirective *MD){
   assert(MD && "MacroDirective should be non-zero!");
   assert(!MD->getPrevious() && "Already attached to a MacroDirective history.");
 
@@ -93,7 +93,7 @@
     II->setChangedSinceDeserialization();
 }
 
-void Preprocessor::setLoadedMacroDirective(IdentifierInfo *II,
+void ::llvm::Preprocessor::setLoadedMacroDirective(IdentifierInfo *II,
                                            MacroDirective *ED,
                                            MacroDirective *MD) {
   // Normally, when a macro is defined, it goes through appendMacroDirective()
@@ -129,7 +129,7 @@
     II->setHasMacroDefinition(false);
 }
 
-ModuleMacro *Preprocessor::addModuleMacro(Module *Mod, IdentifierInfo *II,
+::llvm::ModuleMacro *llvm::Preprocessor::addModuleMacro(Module *Mod, IdentifierInfo *II,
                                           MacroInfo *Macro,
                                           ArrayRef<ModuleMacro *> Overrides,
                                           bool &New) {
@@ -168,7 +168,7 @@
   return MM;
 }
 
-ModuleMacro *Preprocessor::getModuleMacro(Module *Mod,
+::llvm::ModuleMacro *::llvm::Preprocessor::getModuleMacro(Module *Mod,
                                           const IdentifierInfo *II) {
   llvm::FoldingSetNodeID ID;
   ModuleMacro::Profile(ID, Mod, II);
@@ -177,7 +177,7 @@
   return ModuleMacros.FindNodeOrInsertPos(ID, InsertPos);
 }
 
-void Preprocessor::updateModuleMacroInfo(const IdentifierInfo *II,
+void llvm::Preprocessor::updateModuleMacroInfo(const IdentifierInfo *II,
                                          ModuleMacroInfo &Info) {
   assert(Info.ActiveModuleMacrosGeneration !=
              CurSubmoduleState->VisibleModules.getGeneration() &&
@@ -255,7 +255,7 @@
   Info.IsAmbiguous = IsAmbiguous && !IsSystemMacro;
 }
 
-void Preprocessor::dumpMacroInfo(const IdentifierInfo *II) {
+void llvm::Preprocessor::dumpMacroInfo(const IdentifierInfo *II) {
   ArrayRef<ModuleMacro*> Leaf;
   auto LeafIt = LeafModuleMacros.find(II);
   if (LeafIt != LeafModuleMacros.end())
@@ -323,12 +323,12 @@
 
 /// RegisterBuiltinMacro - Register the specified identifier in the identifier
 /// table and mark it as a builtin macro to be expanded.
-static IdentifierInfo *RegisterBuiltinMacro(Preprocessor &PP, const char *Name){
+static ::llvm::IdentifierInfo *RegisterBuiltinMacro(::llvm::Preprocessor &PP, const char *Name){
   // Get the identifier.
-  IdentifierInfo *Id = PP.getIdentifierInfo(Name);
+  ::llvm::IdentifierInfo *Id = PP.getIdentifierInfo(Name);
 
   // Mark it as being a macro that is builtin.
-  MacroInfo *MI = PP.AllocateMacroInfo(SourceLocation());
+  ::llvm::MacroInfo *MI = PP.AllocateMacroInfo(::llvm::SourceLocation());
   MI->setIsBuiltinMacro();
   PP.appendDefMacroDirective(Id, MI);
   return Id;
@@ -336,7 +336,7 @@
 
 /// RegisterBuiltinMacros - Register builtin macros, such as __LINE__ with the
 /// identifier table.
-void Preprocessor::RegisterBuiltinMacros() {
+void ::llvm::Preprocessor::RegisterBuiltinMacros() {
   Ident__LINE__ = RegisterBuiltinMacro(*this, "__LINE__");
   Ident__FILE__ = RegisterBuiltinMacro(*this, "__FILE__");
   Ident__DATE__ = RegisterBuiltinMacro(*this, "__DATE__");
@@ -405,10 +405,10 @@
 
 /// isTrivialSingleTokenExpansion - Return true if MI, which has a single token
 /// in its expansion, currently expands to that token literally.
-static bool isTrivialSingleTokenExpansion(const MacroInfo *MI,
-                                          const IdentifierInfo *MacroIdent,
-                                          Preprocessor &PP) {
-  IdentifierInfo *II = MI->getReplacementToken(0).getIdentifierInfo();
+static bool isTrivialSingleTokenExpansion(const ::llvm::MacroInfo *MI,
+                                          const ::llvm::IdentifierInfo *MacroIdent,
+                                          ::llvm::Preprocessor &PP) {
+  ::llvm::IdentifierInfo *II = MI->getReplacementToken(0).getIdentifierInfo();
 
   // If the token isn't an identifier, it's always literally expanded.
   if (!II) return true;
@@ -438,7 +438,7 @@
 /// isNextPPTokenLParen - Determine whether the next preprocessor token to be
 /// lexed is a '('.  If so, consume the token and return true, if not, this
 /// method should have no observable side-effect on the lexed tokens.
-bool Preprocessor::isNextPPTokenLParen() {
+bool ::llvm::Preprocessor::isNextPPTokenLParen() {
   // Do some quick tests for rejection cases.
   unsigned Val;
   if (CurLexer)
@@ -475,7 +475,7 @@
 
 /// HandleMacroExpandedIdentifier - If an identifier token is read that is to be
 /// expanded as a macro, handle it and return the next token as 'Identifier'.
-bool Preprocessor::HandleMacroExpandedIdentifier(Token &Identifier,
+bool ::llvm::Preprocessor::HandleMacroExpandedIdentifier(Token &Identifier,
                                                  const MacroDefinition &M) {
   emitMacroExpansionWarnings(Identifier);
 
@@ -641,20 +641,20 @@
 
 /// CheckMatchedBrackets - Returns true if the braces and parentheses in the
 /// token vector are properly nested.
-static bool CheckMatchedBrackets(const SmallVectorImpl<Token> &Tokens) {
-  SmallVector<Bracket, 8> Brackets;
-  for (SmallVectorImpl<Token>::const_iterator I = Tokens.begin(),
+static bool CheckMatchedBrackets(const ::llvm::SmallVectorImpl<::llvm::Token> &Tokens) {
+  ::llvm::SmallVector<Bracket, 8> Brackets;
+  for (::llvm::SmallVectorImpl<::llvm::Token>::const_iterator I = Tokens.begin(),
                                               E = Tokens.end();
        I != E; ++I) {
-    if (I->is(tok::l_paren)) {
+    if (I->is(::llvm::tok::l_paren)) {
       Brackets.push_back(Paren);
-    } else if (I->is(tok::r_paren)) {
+    } else if (I->is(::llvm::tok::r_paren)) {
       if (Brackets.empty() || Brackets.back() == Brace)
         return false;
       Brackets.pop_back();
-    } else if (I->is(tok::l_brace)) {
+    } else if (I->is(::llvm::tok::l_brace)) {
       Brackets.push_back(Brace);
-    } else if (I->is(tok::r_brace)) {
+    } else if (I->is(::llvm::tok::r_brace)) {
       if (Brackets.empty() || Brackets.back() == Paren)
         return false;
       Brackets.pop_back();
@@ -670,12 +670,12 @@
 /// Returns false if the token stream cannot be changed.  If this is because
 /// of an initializer list starting a macro argument, the range of those
 /// initializer lists will be place in InitLists.
-static bool GenerateNewArgTokens(Preprocessor &PP,
-                                 SmallVectorImpl<Token> &OldTokens,
-                                 SmallVectorImpl<Token> &NewTokens,
+static bool GenerateNewArgTokens(::llvm::Preprocessor &PP,
+                                 ::llvm::SmallVectorImpl<::llvm::Token> &OldTokens,
+                                 ::llvm::SmallVectorImpl<::llvm::Token> &NewTokens,
                                  unsigned &NumArgs,
-                                 SmallVectorImpl<SourceRange> &ParenHints,
-                                 SmallVectorImpl<SourceRange> &InitLists) {
+                                 ::llvm::SmallVectorImpl<::llvm::SourceRange> &ParenHints,
+                                 ::llvm::SmallVectorImpl<::llvm::SourceRange> &InitLists) {
   if (!CheckMatchedBrackets(OldTokens))
     return false;
 
@@ -684,33 +684,33 @@
   unsigned Braces = 0;
 
   // First token of a new macro argument.
-  SmallVectorImpl<Token>::iterator ArgStartIterator = OldTokens.begin();
+  ::llvm::SmallVectorImpl<::llvm::Token>::iterator ArgStartIterator = OldTokens.begin();
 
   // First closing brace in a new macro argument.  Used to generate
   // SourceRanges for InitLists.
-  SmallVectorImpl<Token>::iterator ClosingBrace = OldTokens.end();
+  ::llvm::SmallVectorImpl<::llvm::Token>::iterator ClosingBrace = OldTokens.end();
   NumArgs = 0;
-  Token TempToken;
+  ::llvm::Token TempToken;
   // Set to true when a macro separator token is found inside a braced list.
   // If true, the fixed argument spans multiple old arguments and ParenHints
   // will be updated.
   bool FoundSeparatorToken = false;
-  for (SmallVectorImpl<Token>::iterator I = OldTokens.begin(),
+  for (::llvm::SmallVectorImpl<::llvm::Token>::iterator I = OldTokens.begin(),
                                         E = OldTokens.end();
        I != E; ++I) {
-    if (I->is(tok::l_brace)) {
+    if (I->is(::llvm::tok::l_brace)) {
       ++Braces;
-    } else if (I->is(tok::r_brace)) {
+    } else if (I->is(::llvm::tok::r_brace)) {
       --Braces;
       if (Braces == 0 && ClosingBrace == E && FoundSeparatorToken)
         ClosingBrace = I;
-    } else if (I->is(tok::eof)) {
+    } else if (I->is(::llvm::tok::eof)) {
       // EOF token is used to separate macro arguments
       if (Braces != 0) {
         // Assume comma separator is actually braced list separator and change
         // it back to a comma.
         FoundSeparatorToken = true;
-        I->setKind(tok::comma);
+        I->setKind(::llvm::tok::comma);
         I->setLength(1);
       } else { // Braces == 0
         // Separator token still separates arguments.
@@ -718,9 +718,9 @@
 
         // If the argument starts with a brace, it can't be fixed with
         // parentheses.  A different diagnostic will be given.
-        if (FoundSeparatorToken && ArgStartIterator->is(tok::l_brace)) {
+        if (FoundSeparatorToken && ArgStartIterator->is(::llvm::tok::l_brace)) {
           InitLists.push_back(
-              SourceRange(ArgStartIterator->getLocation(),
+              ::llvm::SourceRange(ArgStartIterator->getLocation(),
                           PP.getLocForEndOfToken(ClosingBrace->getLocation())));
           ClosingBrace = E;
         }
@@ -728,7 +728,7 @@
         // Add left paren
         if (FoundSeparatorToken) {
           TempToken.startToken();
-          TempToken.setKind(tok::l_paren);
+          TempToken.setKind(::llvm::tok::l_paren);
           TempToken.setLocation(ArgStartIterator->getLocation());
           TempToken.setLength(0);
           NewTokens.push_back(TempToken);
@@ -739,13 +739,13 @@
 
         // Add right paren and store the paren locations in ParenHints
         if (FoundSeparatorToken) {
-          SourceLocation Loc = PP.getLocForEndOfToken((I - 1)->getLocation());
+          ::llvm::SourceLocation Loc = PP.getLocForEndOfToken((I - 1)->getLocation());
           TempToken.startToken();
-          TempToken.setKind(tok::r_paren);
+          TempToken.setKind(::llvm::tok::r_paren);
           TempToken.setLocation(Loc);
           TempToken.setLength(0);
           NewTokens.push_back(TempToken);
-          ParenHints.push_back(SourceRange(ArgStartIterator->getLocation(),
+          ParenHints.push_back(::llvm::SourceRange(ArgStartIterator->getLocation(),
                                            Loc));
         }
 
@@ -766,7 +766,7 @@
 /// token is the '(' of the macro, this method is invoked to read all of the
 /// actual arguments specified for the macro invocation.  This returns null on
 /// error.
-MacroArgs *Preprocessor::ReadMacroCallArgumentList(Token &MacroName,
+::llvm::MacroArgs *llvm::Preprocessor::ReadMacroCallArgumentList(Token &MacroName,
                                                    MacroInfo *MI,
                                                    SourceLocation &MacroEnd) {
   // The number of fixed arguments to parse.
@@ -1057,7 +1057,7 @@
 /// Works like a stack; a TokenLexer adds the macro expanded tokens that is
 /// going to lex in the cache and when it finishes the tokens are removed
 /// from the end of the cache.
-Token *Preprocessor::cacheMacroExpandedTokens(TokenLexer *tokLexer,
+::llvm::Token *llvm::Preprocessor::cacheMacroExpandedTokens(TokenLexer *tokLexer,
                                               ArrayRef<Token> tokens) {
   assert(tokLexer);
   if (tokens.empty())
@@ -1083,7 +1083,7 @@
   return MacroExpandedTokens.data() + newIndex;
 }
 
-void Preprocessor::removeCachedMacroExpandedTokensOfLastLexer() {
+void ::llvm::Preprocessor::removeCachedMacroExpandedTokensOfLastLexer() {
   assert(!MacroExpandingLexersStack.empty());
   size_t tokIndex = MacroExpandingLexersStack.back().second;
   assert(tokIndex < MacroExpandedTokens.size());
@@ -1095,8 +1095,8 @@
 /// ComputeDATE_TIME - Compute the current time, enter it into the specified
 /// scratch buffer, then return DATELoc/TIMELoc locations with the position of
 /// the identifier tokens inserted.
-static void ComputeDATE_TIME(SourceLocation &DATELoc, SourceLocation &TIMELoc,
-                             Preprocessor &PP) {
+static void ComputeDATE_TIME(::llvm::SourceLocation &DATELoc, ::llvm::SourceLocation &TIMELoc,
+                             ::llvm::Preprocessor &PP) {
   time_t TT;
   std::tm *TM;
   if (PP.getPreprocessorOpts().SourceDateEpoch) {
@@ -1112,28 +1112,28 @@
   };
 
   {
-    SmallString<32> TmpBuffer;
+    ::llvm::SmallString<32> TmpBuffer;
     llvm::raw_svector_ostream TmpStream(TmpBuffer);
     if (TM)
       TmpStream << llvm::format("\"%s %2d %4d\"", Months[TM->tm_mon],
                                 TM->tm_mday, TM->tm_year + 1900);
     else
       TmpStream << "??? ?? ????";
-    Token TmpTok;
+    ::llvm::Token TmpTok;
     TmpTok.startToken();
     PP.CreateString(TmpStream.str(), TmpTok);
     DATELoc = TmpTok.getLocation();
   }
 
   {
-    SmallString<32> TmpBuffer;
+    ::llvm::SmallString<32> TmpBuffer;
     llvm::raw_svector_ostream TmpStream(TmpBuffer);
     if (TM)
       TmpStream << llvm::format("\"%02d:%02d:%02d\"", TM->tm_hour, TM->tm_min,
                                 TM->tm_sec);
     else
       TmpStream << "??:??:??";
-    Token TmpTok;
+    ::llvm::Token TmpTok;
     TmpTok.startToken();
     PP.CreateString(TmpStream.str(), TmpTok);
     TIMELoc = TmpTok.getLocation();
@@ -1142,8 +1142,8 @@
 
 /// HasFeature - Return true if we recognize and implement the feature
 /// specified by the identifier as a standard language feature.
-static bool HasFeature(const Preprocessor &PP, StringRef Feature) {
-  const LangOptions &LangOpts = PP.getLangOpts();
+static bool HasFeature(const ::llvm::Preprocessor &PP, ::llvm::StringRef Feature) {
+  const ::llvm::LangOptions &LangOpts = PP.getLangOpts();
 
   // Normalize the feature name, __foo__ becomes foo.
   if (Feature.starts_with("__") && Feature.ends_with("__") &&
@@ -1160,17 +1160,17 @@
 /// HasExtension - Return true if we recognize and implement the feature
 /// specified by the identifier, either as an extension or a standard language
 /// feature.
-static bool HasExtension(const Preprocessor &PP, StringRef Extension) {
+static bool HasExtension(const ::llvm::Preprocessor &PP, ::llvm::StringRef Extension) {
   if (HasFeature(PP, Extension))
     return true;
 
   // If the use of an extension results in an error diagnostic, extensions are
   // effectively unavailable, so just return false here.
   if (PP.getDiagnostics().getExtensionHandlingBehavior() >=
-      diag::Severity::Error)
+      ::llvm::diag::Severity::Error)
     return false;
 
-  const LangOptions &LangOpts = PP.getLangOpts();
+  const ::llvm::LangOptions &LangOpts = PP.getLangOpts();
 
   // Normalize the extension name, __foo__ becomes foo.
   if (Extension.starts_with("__") && Extension.ends_with("__") &&
@@ -1189,17 +1189,17 @@
 /// EvaluateHasIncludeCommon - Process a '__has_include("path")'
 /// or '__has_include_next("path")' expression.
 /// Returns true if successful.
-static bool EvaluateHasIncludeCommon(Token &Tok, IdentifierInfo *II,
-                                     Preprocessor &PP,
-                                     ConstSearchDirIterator LookupFrom,
-                                     const FileEntry *LookupFromFile) {
+static bool EvaluateHasIncludeCommon(::llvm::Token &Tok, ::llvm::IdentifierInfo *II,
+                                     ::llvm::Preprocessor &PP,
+                                     ::llvm::ConstSearchDirIterator LookupFrom,
+                                     const ::llvm::FileEntry *LookupFromFile) {
   // Save the location of the current token.  If a '(' is later found, use
   // that location.  If not, use the end of this location instead.
-  SourceLocation LParenLoc = Tok.getLocation();
+  ::llvm::SourceLocation LParenLoc = Tok.getLocation();
 
   // These expressions are only allowed within a preprocessor directive.
   if (!PP.isParsingIfOrElifDirective()) {
-    PP.Diag(LParenLoc, diag::err_pp_directive_required) << II;
+    PP.Diag(LParenLoc, ::llvm::diag::err_pp_directive_required) << II;
     // Return a valid identifier token.
     assert(Tok.is(tok::identifier));
     Tok.setIdentifierInfo(II);
@@ -1210,16 +1210,16 @@
   do {
     if (PP.LexHeaderName(Tok))
       return false;
-  } while (Tok.getKind() == tok::comment);
+  } while (Tok.getKind() == ::llvm::tok::comment);
 
   // Ensure we have a '('.
-  if (Tok.isNot(tok::l_paren)) {
+  if (Tok.isNot(::llvm::tok::l_paren)) {
     // No '(', use end of last token.
     LParenLoc = PP.getLocForEndOfToken(LParenLoc);
-    PP.Diag(LParenLoc, diag::err_pp_expected_after) << II << tok::l_paren;
+    PP.Diag(LParenLoc, ::llvm::diag::err_pp_expected_after) << II << ::llvm::tok::l_paren;
     // If the next token looks like a filename or the start of one,
     // assume it is and process it as such.
-    if (Tok.isNot(tok::header_name))
+    if (Tok.isNot(::llvm::tok::header_name))
       return false;
   } else {
     // Save '(' location for possible missing ')' message.
@@ -1228,28 +1228,28 @@
       return false;
   }
 
-  if (Tok.isNot(tok::header_name)) {
-    PP.Diag(Tok.getLocation(), diag::err_pp_expects_filename);
+  if (Tok.isNot(::llvm::tok::header_name)) {
+    PP.Diag(Tok.getLocation(), ::llvm::diag::err_pp_expects_filename);
     return false;
   }
 
   // Reserve a buffer to get the spelling.
-  SmallString<128> FilenameBuffer;
+  ::llvm::SmallString<128> FilenameBuffer;
   bool Invalid = false;
-  StringRef Filename = PP.getSpelling(Tok, FilenameBuffer, &Invalid);
+  ::llvm::StringRef Filename = PP.getSpelling(Tok, FilenameBuffer, &Invalid);
   if (Invalid)
     return false;
 
-  SourceLocation FilenameLoc = Tok.getLocation();
+  ::llvm::SourceLocation FilenameLoc = Tok.getLocation();
 
   // Get ')'.
   PP.LexNonComment(Tok);
 
   // Ensure we have a trailing ).
-  if (Tok.isNot(tok::r_paren)) {
-    PP.Diag(PP.getLocForEndOfToken(FilenameLoc), diag::err_pp_expected_after)
-        << II << tok::r_paren;
-    PP.Diag(LParenLoc, diag::note_matching) << tok::l_paren;
+  if (Tok.isNot(::llvm::tok::r_paren)) {
+    PP.Diag(PP.getLocForEndOfToken(FilenameLoc), ::llvm::diag::err_pp_expected_after)
+        << II << ::llvm::tok::r_paren;
+    PP.Diag(LParenLoc, ::llvm::diag::note_matching) << ::llvm::tok::l_paren;
     return false;
   }
 
@@ -1262,15 +1262,15 @@
   // Passing this to LookupFile forces header search to check whether the found
   // file belongs to a module. Skipping that check could incorrectly mark
   // modular header as textual, causing issues down the line.
-  ModuleMap::KnownHeader KH;
+  ::llvm::ModuleMap::KnownHeader KH;
 
   // Search include directories.
-  OptionalFileEntryRef File =
+  ::llvm::OptionalFileEntryRef File =
       PP.LookupFile(FilenameLoc, Filename, isAngled, LookupFrom, LookupFromFile,
                     nullptr, nullptr, nullptr, &KH, nullptr, nullptr);
 
-  if (PPCallbacks *Callbacks = PP.getPPCallbacks()) {
-    SrcMgr::CharacteristicKind FileType = SrcMgr::C_User;
+  if (::llvm::PPCallbacks *Callbacks = PP.getPPCallbacks()) {
+    ::llvm::SrcMgr::CharacteristicKind FileType = ::llvm::SrcMgr::C_User;
     if (File)
       FileType = PP.getHeaderSearchInfo().getFileDirFlavor(*File);
     Callbacks->HasInclude(FilenameLoc, Filename, isAngled, File, FileType);
@@ -1282,7 +1282,7 @@
 
 /// EvaluateHasEmbed - Process a '__has_embed("foo" params...)' expression.
 /// Returns a filled optional with the value if successful; otherwise, empty.
-EmbedResult Preprocessor::EvaluateHasEmbed(Token &Tok, IdentifierInfo *II) {
+::llvm::EmbedResult llvm::Preprocessor::EvaluateHasEmbed(Token &Tok, IdentifierInfo *II) {
   // These expressions are only allowed within a preprocessor directive.
   if (!this->isParsingIfOrElifDirective()) {
     Diag(Tok, diag::err_pp_directive_required) << II;
@@ -1379,11 +1379,11 @@
   return EmbedResult::Found;
 }
 
-bool Preprocessor::EvaluateHasInclude(Token &Tok, IdentifierInfo *II) {
+bool ::llvm::Preprocessor::EvaluateHasInclude(Token &Tok, IdentifierInfo *II) {
   return EvaluateHasIncludeCommon(Tok, II, *this, nullptr, nullptr);
 }
 
-bool Preprocessor::EvaluateHasIncludeNext(Token &Tok, IdentifierInfo *II) {
+bool ::llvm::Preprocessor::EvaluateHasIncludeNext(Token &Tok, IdentifierInfo *II) {
   ConstSearchDirIterator Lookup = nullptr;
   const FileEntry *LookupFromFile;
   std::tie(Lookup, LookupFromFile) = getIncludeNextStart(Tok);
@@ -1394,30 +1394,30 @@
 /// Process single-argument builtin feature-like macros that return
 /// integer values.
 static void EvaluateFeatureLikeBuiltinMacro(llvm::raw_svector_ostream& OS,
-                                            Token &Tok, IdentifierInfo *II,
-                                            Preprocessor &PP, bool ExpandArgs,
+                                            ::llvm::Token &Tok, ::llvm::IdentifierInfo *II,
+                                            ::llvm::Preprocessor &PP, bool ExpandArgs,
                                             llvm::function_ref<
-                                              int(Token &Tok,
+                                              int(::llvm::Token &Tok,
                                                   bool &HasLexedNextTok)> Op) {
   // Parse the initial '('.
   PP.LexUnexpandedToken(Tok);
-  if (Tok.isNot(tok::l_paren)) {
-    PP.Diag(Tok.getLocation(), diag::err_pp_expected_after) << II
-                                                            << tok::l_paren;
+  if (Tok.isNot(::llvm::tok::l_paren)) {
+    PP.Diag(Tok.getLocation(), ::llvm::diag::err_pp_expected_after) << II
+                                                            << ::llvm::tok::l_paren;
 
     // Provide a dummy '0' value on output stream to elide further errors.
-    if (!Tok.isOneOf(tok::eof, tok::eod)) {
+    if (!Tok.isOneOf(::llvm::tok::eof, ::llvm::tok::eod)) {
       OS << 0;
-      Tok.setKind(tok::numeric_constant);
+      Tok.setKind(::llvm::tok::numeric_constant);
     }
     return;
   }
 
   unsigned ParenDepth = 1;
-  SourceLocation LParenLoc = Tok.getLocation();
+  ::llvm::SourceLocation LParenLoc = Tok.getLocation();
   std::optional<int> Result;
 
-  Token ResultTok;
+  ::llvm::Token ResultTok;
   bool SuppressDiagnostic = false;
   while (true) {
     // Parse next token.
@@ -1428,31 +1428,31 @@
 
 already_lexed:
     switch (Tok.getKind()) {
-      case tok::eof:
-      case tok::eod:
+      case ::llvm::tok::eof:
+      case ::llvm::tok::eod:
         // Don't provide even a dummy value if the eod or eof marker is
         // reached.  Simply provide a diagnostic.
-        PP.Diag(Tok.getLocation(), diag::err_unterm_macro_invoc);
+        PP.Diag(Tok.getLocation(), ::llvm::diag::err_unterm_macro_invoc);
         return;
 
-      case tok::comma:
+      case ::llvm::tok::comma:
         if (!SuppressDiagnostic) {
-          PP.Diag(Tok.getLocation(), diag::err_too_many_args_in_macro_invoc);
+          PP.Diag(Tok.getLocation(), ::llvm::diag::err_too_many_args_in_macro_invoc);
           SuppressDiagnostic = true;
         }
         continue;
 
-      case tok::l_paren:
+      case ::llvm::tok::l_paren:
         ++ParenDepth;
         if (Result)
           break;
         if (!SuppressDiagnostic) {
-          PP.Diag(Tok.getLocation(), diag::err_pp_nested_paren) << II;
+          PP.Diag(Tok.getLocation(), ::llvm::diag::err_pp_nested_paren) << II;
           SuppressDiagnostic = true;
         }
         continue;
 
-      case tok::r_paren:
+      case ::llvm::tok::r_paren:
         if (--ParenDepth > 0)
           continue;
 
@@ -1467,9 +1467,9 @@
         } else {
           OS << 0;
           if (!SuppressDiagnostic)
-            PP.Diag(Tok.getLocation(), diag::err_too_few_args_in_macro_invoc);
+            PP.Diag(Tok.getLocation(), ::llvm::diag::err_too_few_args_in_macro_invoc);
         }
-        Tok.setKind(tok::numeric_constant);
+        Tok.setKind(::llvm::tok::numeric_constant);
         return;
 
       default: {
@@ -1488,14 +1488,14 @@
 
     // Diagnose missing ')'.
     if (!SuppressDiagnostic) {
-      if (auto Diag = PP.Diag(Tok.getLocation(), diag::err_pp_expected_after)) {
-        if (IdentifierInfo *LastII = ResultTok.getIdentifierInfo())
+      if (auto Diag = PP.Diag(Tok.getLocation(), ::llvm::diag::err_pp_expected_after)) {
+        if (::llvm::IdentifierInfo *LastII = ResultTok.getIdentifierInfo())
           Diag << LastII;
         else
           Diag << ResultTok.getKind();
-        Diag << tok::r_paren << ResultTok.getLocation();
+        Diag << ::llvm::tok::r_paren << ResultTok.getLocation();
       }
-      PP.Diag(LParenLoc, diag::note_matching) << tok::l_paren;
+      PP.Diag(LParenLoc, ::llvm::diag::note_matching) << ::llvm::tok::l_paren;
       SuppressDiagnostic = true;
     }
   }
@@ -1503,10 +1503,10 @@
 
 /// Helper function to return the IdentifierInfo structure of a Token
 /// or generate a diagnostic if none available.
-static IdentifierInfo *ExpectFeatureIdentifierInfo(Token &Tok,
-                                                   Preprocessor &PP,
+static ::llvm::IdentifierInfo *ExpectFeatureIdentifierInfo(::llvm::Token &Tok,
+                                                   ::llvm::Preprocessor &PP,
                                                    signed DiagID) {
-  IdentifierInfo *II;
+  ::llvm::IdentifierInfo *II;
   if (!Tok.isAnnotation() && (II = Tok.getIdentifierInfo()))
     return II;
 
@@ -1515,7 +1515,7 @@
 }
 
 /// Implements the __is_target_arch builtin macro.
-static bool isTargetArch(const TargetInfo &TI, const IdentifierInfo *II) {
+static bool isTargetArch(const ::llvm::TargetInfo &TI, const ::llvm::IdentifierInfo *II) {
   std::string ArchName = II->getName().lower() + "--";
   llvm::Triple Arch(ArchName);
   const llvm::Triple &TT = TI.getTriple();
@@ -1537,15 +1537,15 @@
 }
 
 /// Implements the __is_target_vendor builtin macro.
-static bool isTargetVendor(const TargetInfo &TI, const IdentifierInfo *II) {
-  StringRef VendorName = TI.getTriple().getVendorName();
+static bool isTargetVendor(const ::llvm::TargetInfo &TI, const ::llvm::IdentifierInfo *II) {
+  ::llvm::StringRef VendorName = TI.getTriple().getVendorName();
   if (VendorName.empty())
     VendorName = "unknown";
   return VendorName.equals_insensitive(II->getName());
 }
 
 /// Implements the __is_target_os builtin macro.
-static bool isTargetOS(const TargetInfo &TI, const IdentifierInfo *II) {
+static bool isTargetOS(const ::llvm::TargetInfo &TI, const ::llvm::IdentifierInfo *II) {
   std::string OSName =
       (llvm::Twine("unknown-unknown-") + II->getName().lower()).str();
   llvm::Triple OS(OSName);
@@ -1557,8 +1557,8 @@
 }
 
 /// Implements the __is_target_environment builtin macro.
-static bool isTargetEnvironment(const TargetInfo &TI,
-                                const IdentifierInfo *II) {
+static bool isTargetEnvironment(const ::llvm::TargetInfo &TI,
+                                const ::llvm::IdentifierInfo *II) {
   std::string EnvName = (llvm::Twine("---") + II->getName().lower()).str();
   llvm::Triple Env(EnvName);
   // The unknown environment is matched only if
@@ -1570,7 +1570,7 @@
 }
 
 /// Implements the __is_target_variant_os builtin macro.
-static bool isTargetVariantOS(const TargetInfo &TI, const IdentifierInfo *II) {
+static bool isTargetVariantOS(const ::llvm::TargetInfo &TI, const ::llvm::IdentifierInfo *II) {
   if (TI.getTriple().isOSDarwin()) {
     const llvm::Triple *VariantTriple = TI.getDarwinTargetVariantTriple();
     if (!VariantTriple)
@@ -1589,8 +1589,8 @@
 }
 
 /// Implements the __is_target_variant_environment builtin macro.
-static bool isTargetVariantEnvironment(const TargetInfo &TI,
-                                const IdentifierInfo *II) {
+static bool isTargetVariantEnvironment(const ::llvm::TargetInfo &TI,
+                                const ::llvm::IdentifierInfo *II) {
   if (TI.getTriple().isOSDarwin()) {
     const llvm::Triple *VariantTriple = TI.getDarwinTargetVariantTriple();
     if (!VariantTriple)
@@ -1602,25 +1602,25 @@
   return false;
 }
 
-static bool IsBuiltinTrait(Token &Tok) {
+static bool IsBuiltinTrait(::llvm::Token &Tok) {
 
 #define TYPE_TRAIT_1(Spelling, Name, Key)                                      \
-  case tok::kw_##Spelling:                                                     \
+  case ::llvm::tok::kw_##Spelling:                                                     \
     return true;
 #define TYPE_TRAIT_2(Spelling, Name, Key)                                      \
   case tok::kw_##Spelling:                                                     \
     return true;
 #define TYPE_TRAIT_N(Spelling, Name, Key)                                      \
-  case tok::kw_##Spelling:                                                     \
+  case ::llvm::tok::kw_##Spelling:                                                     \
     return true;
 #define ARRAY_TYPE_TRAIT(Spelling, Name, Key)                                  \
-  case tok::kw_##Spelling:                                                     \
+  case ::llvm::tok::kw_##Spelling:                                                     \
     return true;
 #define EXPRESSION_TRAIT(Spelling, Name, Key)                                  \
-  case tok::kw_##Spelling:                                                     \
+  case ::llvm::tok::kw_##Spelling:                                                     \
     return true;
 #define TRANSFORM_TYPE_TRAIT_DEF(K, Spelling)                                  \
-  case tok::kw___##Spelling:                                                   \
+  case ::llvm::tok::kw___##Spelling:                                                   \
     return true;
 
   switch (Tok.getKind()) {
@@ -1632,7 +1632,7 @@
 
 /// ExpandBuiltinMacro - If an identifier token is read that is to be expanded
 /// as a builtin macro, handle it and return the next token as 'Tok'.
-void Preprocessor::ExpandBuiltinMacro(Token &Tok) {
+void llvm::Preprocessor::ExpandBuiltinMacro(Token &Tok) {
   // Figure out which token this is.
   IdentifierInfo *II = Tok.getIdentifierInfo();
   assert(II && "Can't be a macro without id info!");
@@ -2093,7 +2093,7 @@
   Tok.setFlagValue(Token::LeadingSpace, HasLeadingSpace);
 }
 
-void Preprocessor::markMacroAsUsed(MacroInfo *MI) {
+void ::llvm::Preprocessor::markMacroAsUsed(MacroInfo *MI) {
   // If the 'used' status changed, and the macro requires 'unused' warning,
   // remove its SourceLocation from the warn-for-unused-macro locations.
   if (MI->isWarnIfUnused() && !MI->isUsed())
@@ -2101,7 +2101,7 @@
   MI->setIsUsed(true);
 }
 
-void Preprocessor::processPathForFileMacro(SmallVectorImpl<char> &Path,
+void llvm::Preprocessor::processPathForFileMacro(SmallVectorImpl<char> &Path,
                                            const LangOptions &LangOpts,
                                            const TargetInfo &TI) {
   LangOpts.remapPathPrefix(Path);
@@ -2114,7 +2114,7 @@
   }
 }
 
-void Preprocessor::processPathToFileName(SmallVectorImpl<char> &FileName,
+void llvm::Preprocessor::processPathToFileName(SmallVectorImpl<char> &FileName,
                                          const PresumedLoc &PLoc,
                                          const LangOptions &LangOpts,
                                          const TargetInfo &TI) {
```

### `src/clang/unittests/Basic/DiagnosticTest.cpp`

```diff
--- a/src/clang/unittests/Basic/DiagnosticTest.cpp
+++ b/src/clang/unittests/Basic/DiagnosticTest.cpp
@@ -14,7 +14,7 @@
 #include <optional>
 
 using namespace llvm;
-using namespace clang;
+using namespace ::llvm;
 
 void clang::DiagnosticsTestHelper(DiagnosticsEngine &diag) {
   unsigned delayedDiagID = 0U;
@@ -29,23 +29,23 @@
 
 // Check that DiagnosticErrorTrap works with SuppressAllDiagnostics.
 TEST(DiagnosticTest, suppressAndTrap) {
-  DiagnosticsEngine Diags(new DiagnosticIDs(),
-                          new DiagnosticOptions,
-                          new IgnoringDiagConsumer());
+  ::llvm::DiagnosticsEngine Diags(new ::llvm::DiagnosticIDs(),
+                          new ::llvm::DiagnosticOptions,
+                          new ::llvm::IgnoringDiagConsumer());
   Diags.setSuppressAllDiagnostics(true);
 
   {
-    DiagnosticErrorTrap trap(Diags);
+    ::llvm::DiagnosticErrorTrap trap(Diags);
 
     // Diag that would set UncompilableErrorOccurred and ErrorOccurred.
-    Diags.Report(diag::err_target_unknown_triple) << "unknown";
+    Diags.Report(llvm::diag::err_target_unknown_triple) << "unknown";
 
     // Diag that would set UnrecoverableErrorOccurred and ErrorOccurred.
-    Diags.Report(diag::err_cannot_open_file) << "file" << "error";
+    Diags.Report(llvm::diag::err_cannot_open_file) << "file" << "error";
 
     // Diag that would set FatalErrorOccurred
     // (via non-note following a fatal error).
-    Diags.Report(diag::warn_mt_message) << "warning";
+    Diags.Report(llvm::diag::warn_mt_message) << "warning";
 
     EXPECT_TRUE(trap.hasErrorOccurred());
     EXPECT_TRUE(trap.hasUnrecoverableErrorOccurred());
@@ -60,17 +60,17 @@
 // Check that FatalsAsError works as intended
 TEST(DiagnosticTest, fatalsAsError) {
   for (unsigned FatalsAsError = 0; FatalsAsError != 2; ++FatalsAsError) {
-    DiagnosticsEngine Diags(new DiagnosticIDs(),
-                            new DiagnosticOptions,
-                            new IgnoringDiagConsumer());
+    ::llvm::DiagnosticsEngine Diags(new ::llvm::DiagnosticIDs(),
+                            new ::llvm::DiagnosticOptions,
+                            new ::llvm::IgnoringDiagConsumer());
     Diags.setFatalsAsError(FatalsAsError);
 
     // Diag that would set UnrecoverableErrorOccurred and ErrorOccurred.
-    Diags.Report(diag::err_cannot_open_file) << "file" << "error";
+    Diags.Report(llvm::diag::err_cannot_open_file) << "file" << "error";
 
     // Diag that would set FatalErrorOccurred
     // (via non-note following a fatal error).
-    Diags.Report(diag::warn_mt_message) << "warning";
+    Diags.Report(llvm::diag::warn_mt_message) << "warning";
 
     EXPECT_TRUE(Diags.hasErrorOccurred());
     EXPECT_EQ(Diags.hasFatalErrorOccurred(), FatalsAsError ? 0u : 1u);
@@ -85,8 +85,8 @@
 
 // Check that soft RESET works as intended
 TEST(DiagnosticTest, softReset) {
-  DiagnosticsEngine Diags(new DiagnosticIDs(), new DiagnosticOptions,
-                          new IgnoringDiagConsumer());
+  ::llvm::DiagnosticsEngine Diags(new ::llvm::DiagnosticIDs(), new ::llvm::DiagnosticOptions,
+                          new ::llvm::IgnoringDiagConsumer());
 
   unsigned numWarnings = 0U, numErrors = 0U;
 
@@ -102,27 +102,27 @@
   EXPECT_EQ(Diags.getNumErrors(), numErrors);
 
   // Check for private variables of DiagnosticsEngine differentiating soft reset
-  DiagnosticsTestHelper(Diags);
+  ::llvm::DiagnosticsTestHelper(Diags);
 
   EXPECT_FALSE(Diags.isDiagnosticInFlight());
   EXPECT_TRUE(Diags.isLastDiagnosticIgnored());
 }
 
 TEST(DiagnosticTest, diagnosticError) {
-  DiagnosticsEngine Diags(new DiagnosticIDs(), new DiagnosticOptions,
-                          new IgnoringDiagConsumer());
-  PartialDiagnostic::DiagStorageAllocator Alloc;
-  llvm::Expected<std::pair<int, int>> Value = DiagnosticError::create(
-      SourceLocation(), PartialDiagnostic(diag::err_cannot_open_file, Alloc)
+  ::llvm::DiagnosticsEngine Diags(new ::llvm::DiagnosticIDs(), new ::llvm::DiagnosticOptions,
+                          new ::llvm::IgnoringDiagConsumer());
+  ::llvm::PartialDiagnostic::DiagStorageAllocator Alloc;
+  llvm::Expected<std::pair<int, int>> Value = ::llvm::DiagnosticError::create(
+      ::llvm::SourceLocation(), ::llvm::PartialDiagnostic(llvm::diag::err_cannot_open_file, Alloc)
                             << "file"
                             << "error");
   ASSERT_TRUE(!Value);
   llvm::Error Err = Value.takeError();
-  std::optional<PartialDiagnosticAt> ErrDiag = DiagnosticError::take(Err);
+  std::optional<::llvm::PartialDiagnosticAt> ErrDiag = ::llvm::DiagnosticError::take(Err);
   llvm::cantFail(std::move(Err));
   ASSERT_FALSE(!ErrDiag);
-  EXPECT_EQ(ErrDiag->first, SourceLocation());
-  EXPECT_EQ(ErrDiag->second.getDiagID(), diag::err_cannot_open_file);
+  EXPECT_EQ(ErrDiag->first, ::llvm::SourceLocation());
+  EXPECT_EQ(ErrDiag->second.getDiagID(), ::llvm::diag::err_cannot_open_file);
 
   Value = std::make_pair(20, 1);
   ASSERT_FALSE(!Value);
@@ -131,21 +131,21 @@
 }
 
 TEST(DiagnosticTest, storedDiagEmptyWarning) {
-  DiagnosticsEngine Diags(new DiagnosticIDs(), new DiagnosticOptions);
+  ::llvm::DiagnosticsEngine Diags(new ::llvm::DiagnosticIDs(), new ::llvm::DiagnosticOptions);
 
-  class CaptureDiagnosticConsumer : public DiagnosticConsumer {
+  class CaptureDiagnosticConsumer : public ::llvm::DiagnosticConsumer {
   public:
-    SmallVector<StoredDiagnostic> StoredDiags;
+    ::llvm::SmallVector<::llvm::StoredDiagnostic> StoredDiags;
 
-    void HandleDiagnostic(DiagnosticsEngine::Level level,
-                          const Diagnostic &Info) override {
-      StoredDiags.push_back(StoredDiagnostic(level, Info));
+    void HandleDiagnostic(::llvm::DiagnosticsEngine::Level level,
+                          const ::llvm::Diagnostic &Info) override {
+      StoredDiags.push_back(::llvm::StoredDiagnostic(level, Info));
     }
   };
 
   CaptureDiagnosticConsumer CaptureConsumer;
   Diags.setClient(&CaptureConsumer, /*ShouldOwnClient=*/false);
-  Diags.Report(diag::pp_hash_warning) << "";
+  Diags.Report(llvm::diag::pp_hash_warning) << "";
   ASSERT_TRUE(CaptureConsumer.StoredDiags.size() == 1);
 
   // Make sure an empty warning can round-trip with \c StoredDiagnostic.
```
