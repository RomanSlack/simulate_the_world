# reads /proc once (plus cgroup cpu twice, 2 s apart); prints one JSON
import os,re,json,time,subprocess,collections
def rd(p):
    try: return open(p,'rb').read().decode('utf8','replace')
    except Exception: return ''
def cg():
    s=rd('/sys/fs/cgroup/cpu.stat')
    m=re.search(r'usage_usec (\d+)',s); t=re.search(r'throttled_usec (\d+)',s)
    if m: return int(m[1])/1e6,(int(t[1])/1e6 if t else 0)
    s=rd('/sys/fs/cgroup/cpuacct/cpuacct.usage') or rd('/sys/fs/cgroup/cpu,cpuacct/cpuacct.usage')
    return (int(s)/1e9 if s else 0),0
def cores():
    s=rd('/sys/fs/cgroup/cpu.max').split()
    if s and s[0]!='max': return int(s[0])/int(s[1])
    q=rd('/sys/fs/cgroup/cpu/cpu.cfs_quota_us').strip(); p=rd('/sys/fs/cgroup/cpu/cpu.cfs_period_us').strip()
    return int(q)/int(p) if q and int(q)>0 else -1
t0=time.time();u0,th0=cg()
up=float(rd('/proc/uptime').split()[0]);hz=os.sysconf('SC_CLK_TCK')
P={}
for d in os.listdir('/proc'):
    if not d.isdigit(): continue
    st=rd(f'/proc/{d}/stat')
    if not st: continue
    r=st.rfind(')');f=st[r+2:].split()
    P[int(d)]=dict(comm=st[st.find('(')+1:r],st=f[0],pp=int(f[1]),ni=int(f[16]),age=up-int(f[19])/hz,rss=int(f[21])*4096)
for p in P: P[p]['cmd']=rd(f'/proc/{p}/cmdline').replace('\0',' ').strip()
kids=collections.defaultdict(list)
for p,v in P.items(): kids[v['pp']].append(p)
def tree(p):
    o=[p]
    for k in kids.get(p,[]): o+=tree(k)
    return o
def lane(p):
    q=p
    while q in P and q>1:
        for s in (P[q].setdefault('cwd',os.readlink(f'/proc/{q}/cwd') if os.path.exists(f'/proc/{q}/cwd') else ''),P[q]['cmd']):
            m=re.search(r'(?:/wt\d?|/target|wt-[a-z])/([A-Za-z0-9._-]+)',s)
            if m: return m[1]
        q=P[q]['pp']
    return '?'
# lock holders from /proc/locks by inode
ino={}
for f in os.listdir('/tmp'):
    if f.startswith('stw-gpu.'):
        ino[os.stat('/tmp/'+f).st_ino]=f
held=collections.defaultdict(list)
for l in rd('/proc/locks').splitlines():
    w=l.split()
    if '->' in w: continue
    try: i=int(w[5].split(':')[2])
    except Exception: continue
    if i in ino: held[ino[i]].append(int(w[4]))
# gpu-lock shells
G=[p for p,v in P.items() if re.search(r'gpu-lock',v['cmd']) and v['comm'] in('gpu-lock','bash','sh') and re.match(r'(\S*bash|\S*sh) \S*gpu-lock',v['cmd'])]
wait=[];run=[]
for p in G:
    if P[p]['pp'] in G: continue
    ch=[k for k in tree(p)[1:]]
    names=[P[k]['comm'] for k in ch]
    real=[n for n in names if n not in('sleep','flock','seq','gpuq')]
    e=dict(pid=p,lane=lane(p),age=int(P[p]['age']),cmd=re.sub(r'^\S+ \S+ ','',P[p]['cmd'])[:150],pp=P[p]['pp'])
    if real: e['kids']=sorted(set(real)); e['hold']=int(max(P[k]['age'] for k in ch if P[k]['comm'] not in('sleep','flock','seq','gpuq'))); e['build']=any(P[k]['comm'] in('cargo','rustc') for k in ch); run.append(e)
    else: wait.append(e)
# which slot
def fdslots():
    o={}
    for f,i in ((v,k) for k,v in ino.items() if '.slot' in v): pass
    return o
eng=[dict(pid=p,lane=lane(p),age=int(v['age']),rss=v['rss']>>20) for p,v in P.items() if v['comm'].startswith('stw') and v['st']!='Z']
C=collections.Counter(v['comm'] for v in P.values() if v['comm'] in('cargo','rustc','sccache','slangc','ld','cc1plus','clippy-driver','rust-lld'))
sf=collections.Counter(v['comm'] for v in P.values() if v['st']=='R')
D=collections.Counter(v['comm'] for v in P.values() if v['st']=='D')
g=subprocess.run(['nvidia-smi','--query-gpu=utilization.gpu,memory.used,memory.total','--format=csv,noheader,nounits'],capture_output=True,text=True).stdout.strip()
def memg():
    c=rd('/sys/fs/cgroup/memory.current') or rd('/sys/fs/cgroup/memory/memory.usage_in_bytes'); m=rd('/sys/fs/cgroup/memory.max') or rd('/sys/fs/cgroup/memory/memory.limit_in_bytes')
    s=rd('/sys/fs/cgroup/memory.stat'); a=re.search(r'^(?:inactive_file|total_inactive_file) (\d+)',s,re.M) or re.search(r'total_inactive_file (\d+)',rd('/sys/fs/cgroup/memory/memory.stat'))
    an=re.search(r'^anon (\d+)',s,re.M); sh=re.search(r'^shmem (\d+)',s,re.M)
    c=int(an[1])+int(sh[1]) if an and sh else int(c or 0)-(int(a[1]) if a else 0)
    return c/2**30,(int(m)/2**30 if m.strip().isdigit() else -1)
s=os.statvfs('/root');w=os.statvfs('/workspace')
gs=[g]
while time.time()-t0<3:
    time.sleep(0.6); gs.append(subprocess.run(['nvidia-smi','--query-gpu=utilization.gpu','--format=csv,noheader,nounits'],capture_output=True,text=True).stdout.strip())
u1,th1=cg();dt=time.time()-t0
print(json.dumps(dict(pin=rd('/tmp/pin.state').strip(),cores=cores(),cpu=(u1-u0)/dt,thr=(th1-th0)/dt,load=rd('/proc/loadavg').split()[0],R=sum(sf.values()),Rtop=sf.most_common(6),Dtop=D.most_common(4),gpu=[g.split(', ')[0]]+gs[1:],vram=g.split(', ')[1:],mem=memg(),disk=(s.f_bavail*s.f_frsize>>30,w.f_bavail*w.f_frsize>>30),slots=re.findall(r'STW_GPU_SLOTS=(\d+)',rd('/workspace/env.sh')),wait=sorted(wait,key=lambda e:-e['age']),run=sorted(run,key=lambda e:-e['age']),eng=eng,C=C,held={k:v for k,v in held.items()},nproc=len(P))))
