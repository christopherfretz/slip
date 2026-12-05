from pathlib import Path
import subprocess
import sys
import tempfile

here = Path(__file__).resolve().parent
k7 = here.parent / 'head_coverage/k7-partial'
source = k7 / 'prove-clang.sh'
poison = here / 'prove-clang-proposed-poison.sh'
root = Path(sys.argv[1]).resolve()
root.mkdir(parents=True, exist_ok=True)
proof = (k7 / 'proof-box.h').read_text()
control = '''template <class T, class Q, void *P> struct W {};
template <class T, void_t<typename T::X> *P> struct W<T, int, P> { static constexpr int v = 1; };
static_assert(W<n::S, int, nullptr>::v == 1);
'''
packed = 'struct PackProbe { char c; int i; };\nstatic_assert(alignof(PackProbe) == 1, "k7 pack from earlier fixture");\n'

cases = {
    'pack-push': (control + '#pragma pack(push, 1)\n', packed + control + '#pragma pack(pop)\n'),
    'pack-set': (control + '#pragma pack(1)\n', packed + control + '#pragma pack()\n'),
    'clang-attribute': tuple(
        (here / 'attribute' / name / 'main.cpp').read_text()
        for name in ('Probe-A1', 'Probe-A2')
    ),
    'line-local': (control + '#line 501 "Probe-A2/entered"\n', control),
    'pragma-operator-diag': (
        control + '_Pragma("clang diagnostic ignored \\"-Wmacro-redefined\\"")\n',
        '#define R 1\n#define R 2\n#undef R\n' + control,
    ),
    'pragma-operator-import': (control + '_Pragma("import")\n', control),
    'pragma-operator-stack': (control + '_Pragma("push_macro(\\"MX\\")")\n', control),
    'assume-nonnull': (
        control + '#pragma clang assume_nonnull begin\n',
        control + '#pragma clang assume_nonnull end\n',
    ),
    'float-control': (
        control + '#pragma float_control(precise, on, push)\n',
        control + '#pragma float_control(pop)\n',
    ),
    'stdc': (
        control + '#pragma STDC FENV_ACCESS ON\n',
        control + '#pragma STDC FENV_ACCESS OFF\n',
    ),
    'region': (control + '#pragma region K7Probe\n', control + '#pragma endregion K7Probe\n'),
}

def run_case(name, first, second, alone, script):
    proof_root = Path(tempfile.mkdtemp(prefix=f'{name}-', dir=root))
    cases = [('Probe-A2', second)] if alone else [('Probe-A1', first), ('Probe-A2', second)]
    for fixture, body in cases:
        fixture_dir = proof_root / fixture
        fixture_dir.mkdir()
        (fixture_dir / 'main.cpp').write_text(body)
        (fixture_dir / 'proof.h').write_text(proof)
    (proof_root / 'cases.txt').write_text('\n'.join(name for name, _ in cases) + '\n')
    result = subprocess.run(['bash', script, proof_root, str(len(cases))], capture_output=True, text=True)
    print(f'{name} {"alone" if alone else "cohort"} {script.name} exit {result.returncode} {proof_root}', flush=True)
    print(result.stdout + result.stderr, end='', flush=True)
    return proof_root

for name, (first, second) in cases.items():
    run_case(name, first, second, False, source)
    run_case(name, first, second, True, source)
    cohort = run_case(name, first, second, False, poison)
    run_case(name, first, second, True, poison)

    if name == 'clang-attribute':
        # The original and scratch wrappers include the same two local files
        # from each fixture. There are no includes within the fixture bodies.
        subprocess.run(
            ['clang++-19', '-std=c++20', '-fsyntax-only', '-MD', '-MF', 'deps.d', 'cohort.cpp'],
            cwd=cohort, capture_output=True, text=True, check=True,
        )
        print('clang-attribute scratch cohort dependency output:', flush=True)
        print((cohort / 'deps.d').read_text(), end='', flush=True)
