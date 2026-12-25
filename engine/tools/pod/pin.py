#!/usr/bin/env python3
"""pod operator, 2026-12-25. Keeps compiles on a limited set of processors so that renders are not throttled.
The pod's limit is a time quota over 128 or 256 host processors, so nice does nothing between two programs on
different processors: once the quota is used up, renders stop together with the compiles. Affinity does work.
Every 3 s: cargo, sccache, rustc and what they start (not what runs under gpu-lock) get B processors,
B falls while the quota runs out in over 30 % of the periods and renders run, and rises again when it does not; second
number in /root/pin.k = smallest share of the quota for compiles (.3). Lanes in /root/pin.free are exempt. One copy only.
Also: /tmp/stw-gpuq/hold = 1 while the card has under 3 GB of free memory (gpuq then grants nothing), and one line a minute in
/root/card.log: time, mean card use %, used and total MB, renders, compile processors, stalled share."""
import os,time,fcntl,re,subprocess
L=open('/tmp/pin.lock','w'); fcntl.flock(L,fcntl.LOCK_EX|fcntl.LOCK_NB)
def rd(p):
    try: return open(p,'rb').read().decode('utf8','replace')
    except OSError: return ''
q=rd('/sys/fs/cgroup/cpu.max').split()
Q=int(q[0])/int(q[1]) if q and q[0]!='max' else int(rd('/sys/fs/cgroup/cpu/cpu.cfs_quota_us'))/1e5
ALL=sorted(os.sched_getaffinity(0))
def busy():
    o={}
    for l in rd('/proc/stat').splitlines():
        m=re.match(r'cpu(\d+) (.*)',l)
        if m: v=[int(x) for x in m[2].split()]; o[int(m[1])]=sum(v[:3])+sum(v[5:8])
    return o
a=busy();time.sleep(5);b=busy(); order=sorted(ALL,key=lambda c:b.get(c,0)-a.get(c,0))
BUILD={'cargo','rustc','sccache','slangc','ld','rust-lld','cc1plus','clippy-driver','cargo-clippy','collect2'}
SKIP={'bash','sh','timeout','sleep','flock','gpuq','nice','seq'}
CARD=[];MIN=0
cur=set();B=0;T0=(0,0);FULL=set(ALL);ME=os.getpid()
NOT={'bash','sh','sshd','rsync','sleep','gpuq','timeout','nvidia-smi','tmux','sftp-server','l5slot','l2slot','buildslot','flock'}
while True:
    P={};K={}
    for d in os.listdir('/proc'):
        if d.isdigit():
            s=rd(f'/proc/{d}/stat'); r=s.rfind(')')
            if r<0: continue
            f=s[r+2:].split(); P[int(d)]=(s[s.find('(')+1:r],int(f[1]),f[0]); K.setdefault(int(f[1]),[]).append(int(d))
    locked=set();st=[p for p,v in P.items() if v[0] in('gpu-lock','bash') and re.match(r'\S*bash\0\S*gpu-lock\0',rd(f'/proc/{p}/cmdline'))]
    locks=list(st)
    while st:
        p=st.pop()
        if p not in locked: locked.add(p); st+=K.get(p,[])
    top=[p for p in locks if P[p][1] not in locked]
    def busy_render(p):
        s=[p]
        while s:
            x=s.pop()
            if P[x][0] not in SKIP and P[x][0] not in BUILD and P[x][2]!='Z': return True
            s+=K.get(x,[])
        return False
    E=sum(map(busy_render,top))
    # feedback: the kernel counts the periods in which the pod used up its quota and everything stood still
    n=0;tp=0
    for f in('/sys/fs/cgroup/cpu.stat','/sys/fs/cgroup/cpu/cpu.stat'):
        for l in rd(f).splitlines():
            if l.startswith('nr_periods'): n=int(l.split()[1])
            if l.startswith('nr_throttled'): tp=int(l.split()[1])
        if n: break
    r=(tp-T0[1])/(n-T0[0]) if T0[0] and n>T0[0] else .2; T0=(n,tp)
    lo=float((rd('/root/pin.k').split()+['','.3'])[1])*Q; hi=.95*Q-E if E else .95*Q
    if not B: want=max(lo,Q-2*E)
    elif E and r>.3: want=B-(2 if r>.7 else 1)
    elif r<.1 or not E: want=B+1
    else: want=B
    want=max(lo,min(hi,want))
    if abs(want-B)>=.5: B=want; cur=set(order[:max(2,round(B))])
    todo=set();st=[p for p,v in P.items() if (v[0] in BUILD or v[0] not in NOT) and p not in locked and p not in(1,ME)]
    while st:
        p=st.pop()
        if p not in todo: todo.add(p); st+=K.get(p,[])
    for p in locked:
        try:
            if os.sched_getaffinity(p)!=FULL:
                for t in os.listdir(f'/proc/{p}/task'): os.sched_setaffinity(int(t),FULL)
        except OSError: pass
    fr=rd('/root/pin.free').split(); free=set()
    if fr:
        rx=re.compile('/(?:wt|target)/(?:'+'|'.join(fr)+')(?:[/\0]|$)')
        st=[]
        for p in todo-locked:
            c=rd(f'/proc/{p}/cmdline')
            try: c+='\0'+os.readlink(f'/proc/{p}/cwd')
            except OSError: pass
            if rx.search(c): st.append(p)
        while st:
            p=st.pop()
            if p not in free: free.add(p); st+=K.get(p,[])
    for p in free:
        try:
            if os.sched_getaffinity(p)!=FULL:
                for t in os.listdir(f'/proc/{p}/task'): os.sched_setaffinity(int(t),FULL)
        except OSError: pass
    for p in todo-locked-free:
        try:
            if os.sched_getaffinity(p)!=cur:
                for t in os.listdir(f'/proc/{p}/task'):
                    try: os.sched_setaffinity(int(t),cur)
                    except OSError: pass
        except OSError: pass
    open('/tmp/pin.state','w').write(f'{time.strftime("%T")} quota {Q:.0f} renders {E} build cpus {len(cur)} stalled {r:.0%} build procs {len(todo-locked)} exempt {len(free)}\n')
    try:
        g=subprocess.run(['nvidia-smi','--query-gpu=utilization.gpu,memory.used,memory.total','--format=csv,noheader,nounits'],capture_output=True,text=True,timeout=10).stdout.split(',')
        u,mu,mt=map(int,g[:3]); CARD.append(u)
        open('/tmp/stw-gpuq/hold','w').write('1\n' if mt-mu<3000 else '0\n')
        if time.time()//60!=MIN:
            MIN=time.time()//60; open('/root/card.log','a').write(f'{time.strftime("%T")} {sum(CARD)//len(CARD)} {mu} {mt} {E} {len(cur)} {r:.2f}\n'); CARD=[]
    except Exception: pass
    time.sleep(3)
