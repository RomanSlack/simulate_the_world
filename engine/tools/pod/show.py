import json,sys,time,os
v='-v' in sys.argv; out=[]
for p in ['stw-pod','stw-pod2','stw-pod3','stw-pod4','stw-pod5','stw-pod6','stw-pod7','stw-pod8']:
    try: d=json.load(open(p+'.json'))
    except Exception as e: out.append(f'{time.strftime("%H:%M")} {p}: NO ANSWER '+open(p+'.err').read()[-150:].replace('\n',' ')); print(out[-1]); continue
    w=d['wait'];r=d['run']
    a=[e['age']//60 for e in w]
    l=(f"{time.strftime('%H:%M')} {p}: cpu {d['cpu']:.0f}/{d['cores']:.0f} runnable {d['R']} | card {'/'.join(d['gpu'])}% vram {int(d['vram'][0])//1024}/{int(d['vram'][1])//1024}G | mem {d['mem'][0]:.0f}/{d['mem'][1]:.0f}G disk {d['disk'][0]}/{d['disk'][1]}G | engines {len(d['eng'])} locked {len(r)}/{(d['slots'] or ['8'])[0]} waiting {len(w)} (over 10 min {sum(x>=10 for x in a)}, oldest {max(a or [0])}) | cargo {d['C'].get('cargo',0)} rustc {d['C'].get('rustc',0)} slangc {d['C'].get('slangc',0)}")
    lh=[e for e in r if e['hold']>600]; l+=f" | held over 10 min {len(lh)}"+(' ('+', '.join(e['lane'] for e in lh)+')' if lh else '')
    out.append(l);print(l)
    if v:
        print('   PIN',d['pin'])
        print('   R',d['Rtop'],'D',d['Dtop'],'thr %.1f'%d['thr'])
        for e in r: print('   RUN',e['pid'],e['lane'],'held',e['hold'],'s',('BUILD ' if e['build'] else '')+e['cmd'][:110],e['kids'][:6])
        for e in w[:40]: print('   WAIT',e['pid'],e['lane'],e['age'],'s',e['cmd'][:90])
if '-n' not in sys.argv: open(''+os.environ.get('PODS_LOG','/tmp/PODS.md')+'','a').write('\n'.join(out)+'\n')
