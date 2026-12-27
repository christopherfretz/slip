"""short.py <run output>: the output without the long paths and repeated error text."""
import re,sys
for l in open(sys.argv[1]):
    l=l.rstrip('\n'); l=re.sub(r'$BUILD/target/594/probe/\S*?/src/','',l)
    if l.startswith('   | ') and ('slip: ' in l or 'moved ' in l) and 'panick' not in l: continue
    l=re.sub(r' is declared in owned file.*',' ... recorded as no member',l); l=l.replace('observer_errors observer ','')
    print(l[:300])
