// One thin shard per cell. Its bounding circle fits inside the cell, so
// crossing strands cost another staggered layer rather than a neighbour scan.
void litter_shard(float2 q, int2 origin, int freq, int seed, float fp, float fine,
                  inout float3 rho, inout float2 tilt, inout float rough)
{
    float2 uv = q * freq + float2(.373, .619) * seed;
    int3 key = int3(int2(floor(uv)) + origin * freq, seed);
    float a = chip_corner(key);
    float b = chip_corner(key + int3(0,0,13));
    float c = chip_corner(key + int3(0,0,37));
    float2 axis = float2(cos(a * 3.141593), sin(a * 3.141593));
    float2 side = float2(-axis.y,axis.x);
    float2 r = frac(uv) - .5 + float2(b,c) * .082;
    float x = dot(r,axis) / (.295 + .067*c);
    float y = dot(r,side) - (.033*b) * (1.0 - x*x);
    float width = seed == 1 ? .019 : seed == 2 ? .059 : .012;
    width *= (1.0 + .25*b) * saturate((1.0-abs(x)) * (seed == 2 ? 1.3 : 4.0));
    float aa = max(.46 * freq * fp, .001);
    float mask = saturate((width + aa - abs(y)) / (2.0*aa)) * min(1.0, width / aa);
    float occlusion = saturate((width * 2.6 + aa - abs(y - width*.55)) / (2.0*aa));
    rho *= 1.0 - .57 * occlusion * min(1.0, width * 2.0 / aa);
    float3 dry = lerp(float3(.084,.037,.016), float3(.291,.136,.046), .5 + .5*b);
    float stripe = saturate(abs(y) / max(.001, width));
    dry *= lerp(.50, 1.05, smoothstep(-.65,.5,fine + c)) * (1.0-.23*abs(x));
    dry *= (.92 + .48*c + .22*fine) * (1.12 - .28 * stripe);
    float relief = clamp(y / max(.001, width), -1.0, 1.0);
    rho = lerp(rho, dry, mask);
    tilt = lerp(tilt, side * (.82*relief + .19*a), mask);
    rough = lerp(rough, .56 + .12*c, mask);
}

// Whole ECEF metres for the integer lattice, sub-metre camera residual
// for the fractional part of each cell. No f32 Earth-scale noise coordinates.
float3 forest_floor(int2 px, float3 p, float3 ns, float fp, float litter,
                    float access, float sunlight, float rock, float3 terrain, float bare, float3 snow)
{
    float3 up = normalize(rp.camera.xyz + p);
    float level = smoothstep(.42, .66, dot(ns, up));
    float reach = rp.woodland_offset.w > .0 ? smoothstep(62.0,96.0,length(p)) : smoothstep(13.0,35.0,length(p));
    float weight = level * litter * (1.0 - reach);
    if (weight < .001) return terrain;
    int3 origin = int3(floor(rp.camera.xyz));
    float3 q = rp.duff.xyz + p;
    float patch = chip_plane(q * 2.0, origin * 2).w;
    float4 humus = chip_plane(q * 11.0, origin * 11);
    // finer lattices only where a pixel still shows them
    float4 crumbs = float4(0.0), grit = float4(0.0);
    if (fp < .024) crumbs = chip_plane(q * 38.0, origin * 38) * (1.0 - smoothstep(.008,.024,fp));
    if (fp < .006) grit = chip_plane(q * 171.0, origin * 171) * (1.0 - smoothstep(.0018,.006,fp));
    float moss = .15 * smoothstep(.20,.67,patch + .53 * humus.w + .26 * crumbs.w);
    weight *= smoothstep(-1.08, -.18, patch + .42 * humus.w + .16 * crumbs.w - .30 * rock);
    float3 rho = lerp(float3(.061,.031,.016), float3(.034,.046,.015), moss);
    rho *= max(.12, .91 + .31 * humus.w + .60 * crumbs.w + .67 * grit.w);
    // Subpixel understory tends toward the same muted green-brown
    // reflectance and occluded ground as the explicit clumps.
    float far = smoothstep(10.0,19.0,length(p)) * smoothstep(.24,.85,litter);
    rho *= lerp(float3(1.0), float3(.51,.86,.55), far);
    float rough = .82 + .10 * crumbs.w;
    float3 tilt = -.16 * humus.xyz - .26 * crumbs.xyz - .32 * grit.xyz;
    if (fp < .018)
    {
        // Project onto the dominant ground plane, not a camera-facing plane.
        float3 u = abs(up.x) > abs(up.y) && abs(up.x) > abs(up.z) ? float3(0,1,0) : float3(1,0,0);
        float3 v = abs(up.z) > max(abs(up.x),abs(up.y)) ? float3(0,1,0) : float3(0,0,1);
        float2 uv = float2(dot(u,q),dot(v,q));
        int2 ij = int2(dot(u,float3(origin)),dot(v,float3(origin)));
        float2 bend = 0.0;
        float3 dry = rho;
        float wax = rough;
        [unroll] for (int i = 1; i <= 6; i++)
            litter_shard(uv, ij, i == 1 ? 4 : i == 2 ? 17 : i*3 + 7, i, fp, grit.w, dry, bend, wax);
        float k = (1.0 - smoothstep(.005,.018,fp)) * (1.0 - .41*moss);
        rho = lerp(rho, dry, k);
        rough = lerp(rough, wax, k);
        tilt += (u*bend.x + v*bend.y) * k;
    }
    float3 n = normalize(ns + tilt - ns * dot(tilt,ns));
    float3 sky = slope_sky(n,up) * access * access * sky_term_factor(px, dot(ns,up), rho);
    float3 direct = rho * saturate(dot(n,rp.sun.xyz));
    if (rp.sun.w > .5)
        direct += mineral_sun(n,normalize(-p),rough,rho);
    float3 lit = rho * sky + direct * rp.sun_w.rgb * sun_height_k(p) * (rp.scale.w > .5 ? sunlight : 1.0);
    // Contact below nearby blades. Only resolve near receivers, and reject
    // foreground leaves separated from the ground by more than a clump.
    if (rp.trees.y > .5 && fp < .032)
    {
        float d0 = vis_depth.Load(int3(px,0));
        float occ = 0.0;
        [unroll] for (int i = 0; i < 8; i++)
        {
            float angle = 2.4*i;
            int2 tap = px + int2(round(float2(cos(angle), sin(angle)) * (1.5 + i)));
            float d = vis_depth.Load(int3(tap,0));
            float dz = length(p) * (1.0 - d0/max(d,1e-12));
            float blade = grass_surface.Load(int3(tap,0)).r;
            occ += blade * smoothstep(-.015,.01,dz) * (1.0 - smoothstep(.23,.43,dz));
        }
        lit *= 1.0 - .087 * occ * (1.0 - smoothstep(.009,.032,fp));
    }
    return lerp(terrain, bare * lit + snow, weight);
}
