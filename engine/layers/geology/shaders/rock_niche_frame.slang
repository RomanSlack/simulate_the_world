// geology qz_niche (ADR 0029), part 1 of 2: the frame a consumer uploads once per frame
// (stw_geology::niche_frame, from the camera's f64 ECEF position). Include this, define
//     OctaveSeed3 qz_seed(uint slot) { return qz_niche_seed(<your frame>, slot); }
// then #include "rock_niche.slang". Include "procgen.slang" first (OctaveSeed3).
// No entry points: included by consumers, not compiled on its own.

struct NicheFrame
{
    float4 n_ja;        // joint set A: normal (ECEF, unit), w its phase at the camera (m, mod 128)
    float4 n_jb;        // joint set B: normal, w phase at the camera (m, mod 224)
    float4 up;          // the regional vertical (ECEF, unit)
    int4 cam_q;         // the camera's planet-fixed lattice point (units of 2^-8 m)
    float4 cam_sub;     // and its remainder in [0, 1) per axis
    uint4 warp_s;       // octave seeds of the two noise slots the cracks use: warp (slot 0)
    uint4 warp_off;
    uint4 mask_s;       // and the crack length mask (slot 19)
    uint4 mask_off;
};

OctaveSeed3 qz_niche_seed(NicheFrame f, uint slot)
{
    OctaveSeed3 o;
    o.s = slot == 0u ? f.warp_s.xyz : f.mask_s.xyz;
    o.off = slot == 0u ? f.warp_off.xyz : f.mask_off.xyz;
    return o;
}
