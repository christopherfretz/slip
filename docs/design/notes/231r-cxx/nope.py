# "Nope twin": the probed name replaced by a member that does not exist. clang's verdict
# (error, or SFINAE) must equal Kiln's; where Kiln accepts what clang rejects, Kiln never
# performed the substitution, and no row or miss can exist for it.
import re, subprocess, os, importlib.util
spec = importlib.util.spec_from_file_location('cases', 'cases.py')
src = open('cases.py').read().split("def render")[0]
ns = {}; exec(src, ns)
KILN = '/build/slip-helper/fable-231r-kiln/target/release/kiln'
os.makedirs('nope', exist_ok=True)
for name, frame, body in ns['CASES']:
    b = re.sub(r'@RAW\{(.*?)\}', lambda m: m.group(1).replace('::X', '::Nope'), body)
    b = re.sub(r'@VT\{(.*?)\}', lambda m: 'void_t<' + m.group(1).replace('::X', '::Nope') + '>', b)
    p = f'nope/{name}.cpp'; open(p, 'w').write('#include "../head.h"\n' + b)
    c = subprocess.run(['/usr/bin/clang++-19','-std=c++20','-fsyntax-only',p],capture_output=True,text=True).returncode
    k = subprocess.run([KILN,'-std=c++20','-fsyntax-only',p],capture_output=True,text=True).returncode
    print(f'{name:28s} clang={"rejects" if c else "accepts"} kiln={"rejects" if k else "accepts"} {"" if (c!=0)==(k!=0) else "<== DIVERGES"}')
