// Driver of plant_sun.slang on the CPU: draws leaves and stems into the two sun maps, looks at
// them from a camera in the scene, and reads every receiver twice: with the tiles of
// sun_range.slang, and with tiles that promise nothing, which is the full kernel.
#include <cstdio>
#include <cstdlib>
#include <vector>
#include <algorithm>
typedef Vector<float, 3> V3; typedef Vector<float, 2> V2;
static const int N = 2048;
static std::vector<float> maps[2];
static std::vector<V2> range[2];
static bool tiles_on; static long loads[2], tile_loads;
float map_load(int m, int x, int y) { loads[m]++; return maps[m][(size_t)y * N + x]; }
float range_load(int m, int x, int y, int low) { tile_loads += !low; return !tiles_on ? 1.f - low : low ? range[m][y * 512 + x].y : range[m][y * 512 + x].x; }

static V3 add(V3 a, V3 b, float k) { return V3(a.x + b.x * k, a.y + b.y * k, a.z + b.z * k); }
static float dot3(V3 a, V3 b) { return a.x * b.x + a.y * b.y + a.z * b.z; }
static V3 cross3(V3 a, V3 b) { return V3(a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x); }
static V3 norm(V3 a) { return add(V3(0, 0, 0), a, 1.f / sqrtf(dot3(a, a))); }
static double rnd() { static uint64_t s = 88172645463325252ull; s ^= s << 13; s ^= s >> 7; s ^= s << 17; return (s >> 11) * (1.0 / 9007199254740992.0); }

static V3 sun, rx, ry; static V2 ahead; // the map's axes across the ray
static V3 to_light(V3 p) { return V3(dot3(p, rx), dot3(p, ry), dot3(p, sun)); }
static const float HALF[2] = { 256.f, 28.f };
// A square leaf of edge e, turned by a and tipped to cos c toward the ray.
static void leaf(int m, V3 p, float e, float a, float c)
{
    V3 q = to_light(p); float k = N / (2 * HALF[m]);
    float u = ((q.x - (m ? ahead.x : 0)) / HALF[m] * .5f + .5f) * N, v = (.5f - (q.y - (m ? ahead.y : 0)) / HALF[m] * .5f) * N, r = .71f * e * k + 1;
    float z = q.z / 1024.f + .5f, ca = cosf(a), sa = sinf(a);
    for (int y = std::max(0, (int)(v - r)); y <= std::min(N - 1, (int)(v + r)); y++)
        for (int x = std::max(0, (int)(u - r)); x <= std::min(N - 1, (int)(u + r)); x++)
        {
            float dx = (x + .5f - u) / k, dy = (y + .5f - v) / k;
            if (fabsf(dx * ca + dy * sa) < .5f * e && fabsf(dy * ca - dx * sa) < .5f * e * c)
                maps[m][(size_t)y * N + x] = std::max(maps[m][(size_t)y * N + x], z);
        }
}
struct Crown { V3 c; float r, h; }; // middle, radius, half height
static void build_range()
{
    for (int m = 0; m < 2; m++) for (int ty = 0; ty < 512; ty++) for (int tx = 0; tx < 512; tx++)
    {
        V2 r(0.f, 1.f);
        for (int y = std::max(0, 4 * ty - 4); y < std::min(N, 4 * ty + 8); y++) for (int x = std::max(0, 4 * tx - 4); x < std::min(N, 4 * tx + 8); x++)
        { float z = maps[m][(size_t)y * N + x]; r.x = std::max(r.x, z); r.y = std::min(r.y, z); }
        range[m][ty * 512 + tx] = r;
    }
}

int main(int argc, char** argv) // [scene] alone, else all of them
{
    setvbuf(stdout, 0, _IOLBF, 0);
    // cover, crown radius (m), height of the crown's middle, half height, leaf area over ground under it, stem width
    struct Scene { const char* name; float cover, r, mid, half, lai, stem, pitch; } scenes[] = {
        { "open", 0, 1, 1, 1, 0, 0, -8 }, { "sage", .25f, .45f, .4f, .4f, 1.5f, 0, -8 }, { "sage-down", .25f, .45f, .4f, .4f, 1.5f, 0, -35 },
        { "oakwood", .7f, 1.8f, 3.2f, 1.8f, 3.5f, .1f, -8 }, { "oakwood-down", .7f, 1.8f, 3.2f, 1.8f, 3.5f, .1f, -35 },
        { "tallwood", .7f, 3.5f, 12, 7, 5, .4f, -8 }, { "random", -1, 0, 0, 0, 0, 0, -20 } };
    int number = 0;
    for (float el : { 70.f, 25.f }) for (auto& s : scenes)
    {
        if (argc > 1 && atoi(argv[1]) != number++) continue;
        float e = el * .0174533f; sun = norm(V3(cosf(e) * .6f, cosf(e) * .8f, sinf(e)));
        rx = norm(cross3(sun, V3(0, 1, 0))); ry = cross3(sun, rx);
        V3 l = to_light(V3(0, 16.8f, 0)); ahead = V2(l.x, l.y);
        for (int m = 0; m < 2; m++) { maps[m].assign((size_t)N * N, 0.f); range[m].assign(512 * 512, V2(0.f, 0.f)); }
        std::vector<Crown> cs;
        float W = 300;
        if (s.cover > 0)
        {
            int n = (int)(-logf(1 - s.cover) * 4 * W * W / (3.14159f * s.r * s.r));
            for (int i = 0; i < n; i++)
            {
                float k = .6f + .8f * (float)rnd();
                Crown c = { V3((float)(rnd() * 2 - 1) * W, (float)(rnd() * 2 - 1) * W, s.mid * k), s.r * k, s.half * k };
                V3 at = to_light(c.c);
                if (c.c.x * c.c.x + c.c.y * c.c.y > 1.5f * c.r * c.r) cs.push_back(c); else continue;
                for (int m = 0; m < 2; m++)
                {
                    if (std::max(fabsf(at.x - (m ? ahead.x : 0)), fabsf(at.y - (m ? ahead.y : 0))) > HALF[m] + s.r + s.half + s.mid) continue; // its shadow misses the map
                    float edge = m ? .06f : .42f; int leaves = (int)(s.lai * 3.14159f * c.r * c.r / (edge * edge) + .5f);
                    for (int j = 0; j < leaves; j++)
                    {
                        float z = (float)rnd() * 2 - 1, a = (float)rnd() * 6.2832f, w = sqrtf(1 - z * z), d = cbrtf((float)rnd());
                        leaf(m, V3(c.c.x + c.r * d * w * cosf(a), c.c.y + c.r * d * w * sinf(a), c.c.z + c.h * d * z), edge, (float)rnd() * 6.2832f, (float)rnd());
                    }
                    for (float z = 0; s.stem > 0 && z < c.c.z; z += .04f) leaf(m, V3(c.c.x, c.c.y, z), std::max(s.stem, m ? .03f : .25f), 0, 1);
                }
            }
        }
        if (s.cover < 0) // any size at any height, in heaps
            for (int i = 0; i < 9000; i++)
            {
                float h = .01f * powf(6000.f, (float)rnd()), size = .03f * powf(100.f, (float)rnd());
                V3 p = add(V3((float)(rnd() * 2 - 1) * 45, (float)(rnd() * 2 - 1) * 45, 0), sun, h / sun.z);
                for (int m = 0; m < 2; m++) leaf(m, p, m ? size : std::max(size, .3f), (float)rnd() * 6.2832f, .3f + .7f * (float)rnd());
            }
        build_range();
        // Every eighth pixel of a 1920 x 1080 picture, 60 degrees wide, from 1.7 m.
        const int S = 8, PW = 1920 / S, PH = 1080 / S; const float F = 1663.f;
        float p = s.pitch * .0174533f; V3 f(0, cosf(p), sinf(p)), up(0, -sinf(p), cosf(p)), o(0, 0, 1.7f);
        std::vector<float> hit(PW * PH, 1e9f); std::vector<char> plant(PW * PH, 0);
        auto ray = [&](int x, int y) { return norm(add(add(f, V3(1, 0, 0), (x * S + 4 - 960) / F), up, (540 - y * S - 4) / F)); };
        for (int y = 0; y < PH; y++) for (int x = 0; x < PW; x++) { V3 d = ray(x, y); if (d.z < -1e-3f) hit[y * PW + x] = -o.z / d.z; }
        for (const Crown& c : cs)
        {
            V3 m = add(c.c, o, -1); float z = dot3(m, f), R = std::max(c.r, c.h);
            if (z < -R || z > 260) continue;
            int x0 = 0, x1 = PW - 1, y0 = 0, y1 = PH - 1;
            if (z > 1.5f * R)
            {
                float g = F / (z - R), u = 960 + m.x * F / z, v = 540 - dot3(m, up) * F / z, w = g * R * 1.3f;
                x0 = std::max(x0, (int)((u - w) / S) - 1); x1 = std::min(x1, (int)((u + w) / S) + 1);
                y0 = std::max(y0, (int)((v - w) / S) - 1); y1 = std::min(y1, (int)((v + w) / S) + 1);
            }
            for (int y = y0; y <= y1; y++) for (int x = x0; x <= x1; x++)
            {
                V3 d = ray(x, y), a((o.x - c.c.x) / c.r, (o.y - c.c.y) / c.r, (o.z - c.c.z) / c.h), b(d.x / c.r, d.y / c.r, d.z / c.h);
                float A = dot3(b, b), B = dot3(a, b), D = B * B - A * (dot3(a, a) - 1);
                if (D <= 0) continue;
                float in = std::max((-B - sqrtf(D)) / A, 0.f), out = (-B + sqrtf(D)) / A, t = in - logf((float)rnd() + 1e-9f) * c.r / (.5f * s.lai);
                if (t < out && t < hit[y * PW + x]) { hit[y * PW + x] = t; plant[y * PW + x] = 1; }
            }
        }
        long n = 0, near = 0, lit = 0, dark = 0, on = 0, off = 0; double mean = 0, high = 0, err = 0, worst = 0, herr = 0, hworst = 0; long full[2] = {}, less[2] = {}, tl = 0;
        for (int y = 0; y < PH; y++) for (int x = 0; x < PW; x++)
        {
            float t = hit[y * PW + x]; bool leafy = plant[y * PW + x];
            if (t > 250) continue;
            V3 q = to_light(add(o, ray(x, y), t)); float h0, h1;
            tiles_on = false; loads[0] = loads[1] = 0; float a = sun_at(q, ahead, leafy, &h0); full[0] += loads[0]; full[1] += loads[1];
            tiles_on = true; loads[0] = loads[1] = 0; tile_loads = 0; float b = sun_at(q, ahead, leafy, &h1); less[0] += loads[0]; less[1] += loads[1]; tl += tile_loads;
            n++; near += t < 28; lit += a >= 1; dark += a <= 0; on += leafy; off += fabsf(a - b) > 1 / 255.f;
            mean += a; high += h0; err += fabs(a - b); worst = std::max(worst, (double)fabsf(a - b)); herr += fabs(h0 - h1); hworst = std::max(hworst, (double)fabsf(h0 - h1));
        }
        double k = 1.0 / n;
        printf("%s %g  %ld %.3f %.3f %.3f %.3f  %.2f %.2f  %.2f %.2f %.2f  %.9g %.9g  %.2g %.2g %.2g %.2g %.2g\n", s.name, el, n, near * k, on * k, lit * k, dark * k,
            full[1] * k, full[0] * k, less[1] * k, less[0] * k, tl * k, mean * k, high * k, err * k, worst, herr * k, hworst, off * k);
    }
}
