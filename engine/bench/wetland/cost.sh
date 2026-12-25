#!/bin/bash
# cost.sh BIN OUT: start-up with and without the rivers, then per-pass times of 600 frames at a bank and in the marsh.
B=$1; O=$2; mkdir -p $O
F="--clouds --trees --grass --shrubs --rock --forest --materials analytic"
for k in 1 2; do for f in "" --rivers; do
  tools/gpu-lock --shared python3 -c 'import resource,subprocess,sys,time
t=time.time(); subprocess.run(sys.argv[1:],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL); u=resource.getrusage(resource.RUSAGE_CHILDREN)
print("start %-12s %.1f s, cpu %.1f s, rss %.2f GB"%(sys.argv[-1],time.time()-t,u.ru_utime+u.ru_stime,u.ru_maxrss/1e6))' timeout 100 $B --headless --no-hud --stand 40.701214,-111.858794,156,0 --shots 0 --shots-dir $O/start --warm 2 $F $f
done; done
for p in bank2:40.639244,-111.922542,271,-6 marsh2:40.774631,-111.931172,222,-7; do
  tools/gpu-lock --shared timeout 110 $B --headless --no-hud --stand ${p#*:} --frames 0:600 --per-pass --stats $O/${p%%:*}.jsonl $F --rivers > $O/${p%%:*}.txt 2>&1 || tail -n 3 $O/${p%%:*}.txt
done
