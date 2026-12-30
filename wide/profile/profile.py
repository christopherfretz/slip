#!/usr/bin/env python3
"""Table B: where the CPU time of one phase goes, from the stacks of watch.py.

    profile.py PHASE FILE.data... [--top N] [--tree DEPTH] [--under NAME]

Each sample gets ONE class, by the first rule that fits, from the outermost
frame inwards:
  (e) store    a frame of Slip's store or of its run records
  (c) digest   a frame of the outcome digest (ReaderOutcome, outcome_digest)
  (b) records  a frame that writes or keys a record of the front end
  (a) reading  below the front end's parse of the unit
  (d) Slip     below Slip's callback; `d1` when the innermost named frames
               are front end code that Slip asked, `d2` when they are Slip's
  other        neither (start, exit)
Then (d) by piece, the functions by self time, and the functions by inclusive time (a function counts once in a sample), and
with --tree the call tree down to DEPTH. --under keeps the samples that hold
the function NAME and starts their stacks there.
"""
import collections
import re
import subprocess
import sys

args, files, top, tree, under = sys.argv[1:], [], 40, 0, None
phase = args.pop(0)
while args:
    a = args.pop(0)
    if a == '--top':
        top = int(args.pop(0))
    elif a == '--tree':
        tree = int(args.pop(0))
    elif a == '--under':
        under = args.pop(0)
    else:
        files.append(a)


def clean(s):
    s = re.sub(r'\.llvm\.\d+.*$', '', s)
    m = re.match(r'_ZN(.*)E$', s)
    if m:
        body, parts = m.group(1), []
        while body:
            n = re.match(r'(\d+)', body)
            if not n:
                break
            k = int(n.group(1))
            parts.append(body[len(n.group(1)):len(n.group(1)) + k])
            body = body[len(n.group(1)) + k:]
        s = '::'.join(p for p in parts if not re.fullmatch(r'h[0-9a-f]{16}', p))
        for x, y in (('$LT$', '<'), ('$GT$', '>'), ('$u20$', ' '), ('$RF$', '&'), ('$C$', ','), ('..', '::'),
                     ('$LP$', '('), ('$RP$', ')'), ('$u7b$', '{'), ('$u7d$', '}')):
            s = s.replace(x, y)
    return re.sub(r'::h[0-9a-f]{16}$', '', s)


def stacks():
    for f in files:
        p = subprocess.Popen(['perf', 'script', '--no-inline', '-F', 'comm,ip,sym', '-i', f],
                             stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True, errors='replace')
        stack, comm = None, ''
        for line in p.stdout:
            if not line.strip():
                if stack is not None:
                    yield comm, stack[::-1]
                stack = None
            elif stack is None:
                comm, stack = line.strip(), []
            else:
                stack.append(clean(line.strip().split(' ', 1)[1]))
        if stack:
            yield comm, stack[::-1]


STORE = re.compile(r'slip_exec::store|StoreBlobSink|publish_(blob|shard|object|facts)|Shard::(to|from)_bytes')
DIGEST = re.compile(r'ReaderOutcome|outcome_digest|outcome_map|kiln_\w+::outcome')
RECORDS = re.compile(r'written_ref|subst_(key|row)|decl_extent|pp_record|record_lookup|lookup_log|discard_mark|'
                     r'static_init_fact|builtin_literal|odr_use')
PARSE = re.compile(r'kiln_parse::parse_to_end|run_front_end')
SLIP = re.compile(r'\bslip_\w+::')
KILN = re.compile(r'\bkiln_\w+::')


def kind(stack):
    slip = next((i for i, f in enumerate(stack) if SLIP.search(f) and 'parse_observer' not in f
                 and 'slip_kiln::parse' not in f), None)
    parse = next((i for i, f in enumerate(stack) if 'parse_to_end' in f or 'parse_translation_unit' in f), None)
    if any(STORE.search(f) for f in stack):
        return 'e store'
    if any(DIGEST.search(f) for f in stack):
        return 'c digest'
    if parse is not None and (slip is None or slip > parse):
        return 'b records' if any(RECORDS.search(f) for f in stack[parse:]) else 'a reading'
    if slip is not None:
        named = [f for f in stack if SLIP.search(f) or KILN.search(f)]
        return 'd1 Slip asks the front end' if KILN.search(named[-1]) and not SLIP.search(named[-1]) \
            else 'd2 Slip itself'
    if any(KILN.search(f) for f in stack):
        return 'b records' if any(RECORDS.search(f) for f in stack) else 'a reading'
    return 'other'


PIECES = (('placement of the cuts', r'placement_at|placement_checks|observed_at|placement_admissible'),
          ('requalification', r'relocate::requalify|kiln_driver::requal'),
          ('survey rows', r'extract_with_declarations|collect_survey_rows'),
          ('spelling checks', r'slip_digest::spelling'),
          ('walk of the tree into keys', r'slip_digest::'),
          ('rest of Slip', r'slip_\w+::'))
kinds, incl, total = collections.Counter(), collections.Counter(), 0
pieces, leaf = collections.Counter(), collections.Counter()
root = {}
for comm, stack in stacks():
    stack = [f for f in stack if f != '[unknown]']
    if under:
        at = next((i for i, f in enumerate(stack) if under in f), None)
        if at is None:
            continue
        stack = stack[at:]
    total += 1
    k = kind(stack)
    kinds[k] += 1
    if k[0] == 'd':
        pieces[next((n for n, r in PIECES if any(re.search(r, f) for f in stack)), 'rest of Slip')] += 1
    if stack:
        leaf[stack[-1]] += 1
    for f in set(stack):
        incl[f] += 1
    node = root
    for f in stack[:tree]:
        child = node.setdefault(f, [0, {}])
        child[0] += 1
        node = child[1]

print('%s: %d samples, %d files' % (phase, total, len(files)))
for k, n in sorted(kinds.items()):
    print('  %-28s %5.1f %%' % (k, 100 * n / max(total, 1)))
print('(d) by piece:')
for k, n in pieces.most_common():
    print('  %-28s %5.1f %%' % (k, 100 * n / total))
print('self:')
for f, n in leaf.most_common(12):
    print('  %5.1f %%  %s' % (100 * n / total, f[:150]))
print('inclusive:')
for f, n in incl.most_common(top):
    who = 'Slip' if SLIP.search(f) else 'front end' if KILN.search(f) else '-'
    print('  %5.1f %%  %-9s %s' % (100 * n / total, who, f[:150]))


def show(node, depth):
    for f, (n, sub) in sorted(node.items(), key=lambda x: -x[1][0]):
        if n * 100 >= total * 1.5:
            print('  %5.1f %% %s%s' % (100 * n / total, '  ' * depth, f[:140]))
            show(sub, depth + 1)


if tree:
    print('tree:')
    show(root, 0)
