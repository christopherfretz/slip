"""mains.py OUT : OUT/mains.json, the source file of each reader; export.py names the readers with it."""
import glob, json, os, subprocess, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import SLIP
out = sys.argv[1]
s = json.loads(subprocess.check_output([SLIP, 'dump', glob.glob(out + '/store/plans/*')[0]], env=dict(os.environ, SLIP_HARNESS='1')))['sections']
json.dump({x['id']: x['main']['path'] if isinstance(x['main'], dict) else x['main'] for x in s['observers']}, open(out + '/mains.json', 'w'))
