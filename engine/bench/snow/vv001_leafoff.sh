set -u
O=out/snow/mc
V="--headless --no-hud --materials analytic --trees --forest --rock --warm 400 --shots 0 --stand 40.604731,-111.934960,69.551,-0.1 --eye 1.7 --fov 11.679 --size 1408x1056"
for arm in main branch; do
  tools/gpu-lock --shared timeout -k 10 300 $O/stw_$arm $V --utc 2012-11-20T20:00 --shots-dir $O/vv001_nov_$arm > $O/vv001_nov_$arm.log 2>&1 || tail -3 $O/vv001_nov_$arm.log
done
tools/gpu-lock --shared timeout -k 10 300 $O/stw_branch $V --utc 2013-02-01T19:30 --snow --wb d65 --exif 8,0.004,100 --shots-dir $O/vv001_snow_branch > $O/vv001_snow.log 2>&1 || tail -3 $O/vv001_snow.log
rm -f $O/stw_main $O/stw_branch
