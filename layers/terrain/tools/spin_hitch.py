#!/usr/bin/env python3
"""Spin hitch summary (terrain-0028) from apps/stw --stats JSONL of a run with
--input-script apps/stw/scripts/spin.txt: over the turns (script time 4 to 9 s), wall frame
p50/p99, frames over 12 ms, terrain residency p99/max, residency part 4 (page events,
request sort, allocation) p99, CPU frame and present p99.

    spin_hitch.py RUN_DIR [RUN_DIR ...]     (each holds stats.jsonl)
"""
import json,sys,numpy as np
for d in sys.argv[1:]:
    L=[json.loads(l) for l in open(d+'/stats.jsonl')]
    f=[x for x in L if x.get('type')=='frame']
    t=np.cumsum([x['wall_ms'] for x in f])/1e3
    sel=[x for x,tt in zip(f,t) if 4<=tt<9]
    w=np.array([x['wall_ms'] for x in sel]); r=np.array([x['terrain_residency_ms'] for x in sel]); rp=np.array([x['res_parts'] for x in sel])
    big=w>12
    print(f"{d:24s} n {len(sel)} wall p50 {np.median(w):.1f} p99 {np.percentile(w,99):.1f} >12ms {big.sum()} | residency p99 {np.percentile(r,99):.2f} max {r.max():.2f} | part4 p99 {np.percentile(rp[:,4],99):.2f} | cpu frame p99 {np.percentile([x['frame_cpu_ms'] for x in sel],99):.2f} present p99 {np.percentile([x['present_ms'] for x in sel],99):.2f}")
