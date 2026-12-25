// Driver of crown_walk.slang on the CPU: prints lines the Rust test reads (tests/crown_walk.rs).
#include <cstdio>
#include <vector>
typedef Vector<float, 3> V3; typedef Vector<float, 2> V2; typedef Vector<uint32_t, 3> U3;
struct C { V3 b; float h, r; U3 id; };
static V3 operator*(V3 a, float k) { return V3(a.x * k, a.y * k, a.z * k); }
static float dot3(V3 a, V3 b) { return a.x * b.x + a.y * b.y + a.z * b.z; }
static V3 norm(V3 a) { return a * (1.f / sqrtf(dot3(a, a))); }
static V3 cross3(V3 a, V3 b) { return V3(a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x); }
static double rnd() { static uint64_t s = 88172645463325252ull; s ^= s << 13; s ^= s >> 7; s ^= s << 17; return (s >> 11) * (1.0 / 9007199254740992.0); }
int main()
{
    const V3 up = norm(V3(-.2817f, -.7042f, .6516f)), east = norm(cross3(V3(0, 0, 1), up)), north = cross3(up, east);
    const float cin_[3] = { .92f, .6f, .3f }, slope[3] = { 0, .5f, .5f }, sun_el[4] = { 18, 30, 50, 70 }, view_el[3] = { 12, 40, 80 };
    const V3 cum(.25f, .6f, 1.f); const float hbar = .25f * 1.3f + .35f * 2.5f + .4f * 4.5f;
    for (int ci = 0; ci < 3; ci++) for (int sl = 0; sl < 3; sl++)
    {
        float a = sl == 2 ? 2.4f : .6f;
        V3 n = norm(up + (east * cosf(a) + north * sinf(a)) * slope[sl]);
        float m = (-1 + sqrtf(1 + 1.6f * -logf(1 - cin_[ci]))) / .8f, r = sqrtf(m / 3.14159265f) * 2;
        std::vector<C> cs; float hmax = 0;
        for (int i = -24; i <= 24; i++) for (int j = -24; j <= 24; j++) for (int k = -24; k <= 24; k++)
        {
            C c; V2 hr; crown_at(i, j, k, n, r, cum, hbar, &c.b, &hr, &c.id); c.h = hr.x; c.r = hr.y;
            if (c.r > 0) { cs.push_back(c); if (c.h > hmax) hmax = c.h; }
        }
        for (int se = 0; se < 4; se++) for (int az = 0; az < 3; az++)
        {
            float e = sun_el[se] * .0174533f, z = az * 2.1f + .3f;
            V3 l = up * sinf(e) + (east * cosf(z) + north * sinf(z)) * cosf(e);
            if (dot3(l, n) < .1f) continue;
            // 1. the walk against every crown there is, from the ground and from inside the canopy
            double err = 0, bias = 0, mean = 0; int N = 200; int bad = 0;
            for (int q = 0; q < N; q++)
            {
                V3 x = (east * (float)(rnd() * 44 - 22) + north * (float)(rnd() * 44 - 22)); x = x - n * dot3(x, n) + n * (float)(q % 2 ? rnd() * 3 : 0);
                double t = 1; for (const C& c : cs) t *= passes(x, l, n, c.b, c.h, c.r, .1f);
                double w = walk(x, l, n, r, cum, hbar, hmax, .1f);
                err += fabs(w - t); bias += w - t; mean += t; bad += fabs(w - t) > .1;
            }
            printf("walk %g %d %g %d %g %g %g %g\n", cin_[ci], sl, sun_el[se], az, mean / N, bias / N, err / N, (double)bad / N);
            // 2. the mean of drawn crowns and ground against the far terms
            for (int ve = 0; ve < 3; ve++)
            {
                float f = view_el[ve] * .0174533f, y = 1.1f + 2.f * ve;
                V3 v = up * sinf(f) + (east * cosf(y) + north * sinf(y)) * cosf(f);
                if (dot3(v, n) < .1f) continue;
                int M = 1500, g = 0, k = 0; double lit = 0, dir = 0, sky = 0;
                for (int q = 0; q < M; q++)
                {
                    V3 x = (east * (float)(rnd() * 44 - 22) + north * (float)(rnd() * 44 - 22)); x = x - n * dot3(x, n);
                    float best = -1; const C* hit = 0; V3 nr = n; float hz = 0;
                    for (const C& c : cs)
                    {
                        float s = 2 * c.r / c.h; V3 rel = x - (c.b + n * (.5f * c.h)); V3 rs = rel + n * (dot3(rel, n) * (s - 1)), ds = v + n * (dot3(v, n) * (s - 1));
                        float A = dot3(ds, ds), B = dot3(rs, ds), D = B * B - A * (dot3(rs, rs) - c.r * c.r);
                        if (D <= 0) continue; float t = (-B + sqrtf(D)) / A; // the side toward the eye
                        if (t > best && t > 0) { best = t; hit = &c; V3 ps = (rs + ds * t) * (1 / c.r); hz = dot3(ps, n); nr = norm(ps + n * (hz * (s - 1))); }
                    }
                    if (!hit) { g++; lit += walk(x, l, n, r, cum, hbar, hmax, .05f); continue; }
                    k++; float T = walk(x + v * best, l, n, r, cum, hbar, hmax, .05f), c = dot3(nr, l), z = dot3(x + v * best, n) / (.5f * hbar) - 1, o = open_at(z > 1 ? 1 : z, cin_[ci], r / (.5f * hbar));
                    dir += point_light(T, c, o);
                    sky += .5 * (1 + dot3(nr, n)) * o;
                }
                Vector<float, 4> w = far_terms(cin_[ci], V3(r, .5f * hbar, .5f * hbar), v, l, n);
                printf("mean %g %d %g %d %g  %g %g  %g %g  %g %g  %g %g  %g %g %g\n", cin_[ci], sl, sun_el[se], az, view_el[ve], g / (double)M, w.x, g ? lit / g : 0, w.y, dir / k, w.z, sky / k, w.w, dot3(l, n), dot3(v, n), dot3(l, v));
            }
        }
    }
}
