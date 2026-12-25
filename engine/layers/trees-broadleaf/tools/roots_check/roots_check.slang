// CPU build of ../../shaders/roots.slang for run.sh.
#include "../../shaders/roots.slang"

export __extern_cpp void roots_c(Ptr<uint> i, Ptr<float> f, Ptr<float> o, Ptr<uint> id)
{
    RootTrunk t;
    t.seed = uint4(i[0], i[1], i[2], i[3]);
    if (i[4] == 0u) t.kind = ROOT_SPRUCE; else if (i[4] == 1u) t.kind = ROOT_PINE; else t.kind = ROOT_BROAD;
    t.collar = f[0];
    RootBare b = roots_at(t, float2(f[1], f[2]), f[3], f[4]);
    o[0] = b.up; o[1] = b.cover; o[2] = b.radius; o[3] = b.dir.x; o[4] = b.dir.y; o[5] = b.along;
    id[0] = b.id;
}
