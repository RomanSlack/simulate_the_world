#!/usr/bin/python3 -I
"""pod operator, 2026-12-25. Stands in for slangc on the pods: gives back the SPIR-V of an earlier compile when the
arguments, the source and every file it included (slangc's own -depfile list) have the same content, in any worktree.
Identical compiles at the same moment wait for the first. Anything unusual runs the real slangc (slangc.real) unchanged."""
import sys,os,hashlib,json,re,subprocess,shutil,fcntl,time
REAL=os.path.join(os.path.dirname(os.path.abspath(__file__)),'slangc.real');C='/root/slangcache'
A=sys.argv[1:]
def plain(): os.execv(REAL,[REAL]+A)
def h(p):
    try: return hashlib.sha256(open(p,'rb').read()).hexdigest()
    except OSError: return None
def log(s):
    try: open(C+'/log','a').write(f'{int(time.time())} {s}\n')
    except OSError: pass
try:
    if A.count('-o')!=1 or '-depfile' in A or os.environ.get('STW_SLANG_NOCACHE'): plain()
    o=A.index('-o')+1; out=os.path.abspath(A[o]); src=[a for i,a in enumerate(A) if a.endswith('.slang') and i!=o]
    if len(src)!=1 or not out.endswith('.spv'): plain()
    m=re.match(r'(.*?)/(?:layers|apps|bench|spikes)/',src[0]+'/')
    if not src[0].startswith('/') or not m: plain()
    P=m[1]; g=lambda a:a.replace(P+'/','@/')
    k=hashlib.sha256(json.dumps(['1',[('@OUT' if i==o else g(a)) for i,a in enumerate(A)],h(src[0])]).encode()).hexdigest()[:40]
    d=f'{C}/{k}'; os.makedirs(d,exist_ok=True)
    def find():
        for f in sorted(os.listdir(d),reverse=True):
            if not f.endswith('.json'): continue
            try: e=json.load(open(f'{d}/{f}'))
            except (OSError,ValueError): continue
            if all(h(p.replace('@/',P+'/',1) if p.startswith('@/') else p)==x for p,x in e['deps'].items()):
                t=f'{out}.tmp{os.getpid()}'; shutil.copyfile(f'{d}/{e["spv"]}',t); os.replace(t,out); return True
        return False
    base=os.path.basename(src[0])
    if find(): log('hit '+base); sys.exit(0)
    L=open(d+'/lock','w'); end=time.time()+240
    while True:
        try: fcntl.flock(L,fcntl.LOCK_EX|fcntl.LOCK_NB); break
        except OSError:
            if time.time()>end: log('timeout '+base); plain()
            time.sleep(.5)
    if find(): log('hit-after-wait '+base); sys.exit(0)
except SystemExit: raise
except Exception as e: log(f'error before {e!r}'); plain()
dep=f'{d}/dep.{os.getpid()}'; t=time.time()
r=subprocess.run([REAL]+A+['-depfile',dep])
if r.returncode: 
    try: os.unlink(dep)
    except OSError: pass
    sys.exit(r.returncode if r.returncode>0 else 1)
try:
    s=open(dep).read().replace('\\\n',' '); os.unlink(dep)
    s=s[s.index(': ')+2:].split('\n')[0]
    fs=[x.replace('\\ ',' ').replace('\\:',':') for x in re.split(r'(?<!\\)\s+',s.strip())]
    fs=[os.path.normpath(os.path.join(os.getcwd(),x)) for x in fs if x]
    if os.path.normpath(src[0]) not in fs or any(not os.path.isfile(x) for x in fs) or any(os.stat(x).st_mtime>t for x in fs): log('not kept '+base); sys.exit(0)
    n=f'{int(t*1000)}-{os.getpid()}'; shutil.copyfile(out,f'{d}/{n}.spv')
    j={'spv':n+'.spv','deps':{(x.replace(P+'/','@/',1) if x.startswith(P+'/') else x):h(x) for x in fs}}
    open(f'{d}/{n}.tmp','w').write(json.dumps(j)); os.rename(f'{d}/{n}.tmp',f'{d}/{n}.json')
    log(f'miss {base} {time.time()-t:.0f} s')
except SystemExit: raise
except Exception as e: log(f'error after {e!r}')
