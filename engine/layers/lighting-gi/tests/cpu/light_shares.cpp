// Driver of light_shares.slang on the CPU: prints lines tests/light_shares.rs reads.
#include <cstdio>
typedef Vector<float, 3> V3;
static V3 operator*(V3 a, float k) { return V3(a.x * k, a.y * k, a.z * k); }
static V3 cross3(V3 a, V3 b) { V3 c(a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x); return c * (1.f / sqrtf(c.x * c.x + c.y * c.y + c.z * c.z)); }
static float step_(float a, float b, float x) { float t = (x - a) / (b - a); t = t < 0 ? 0 : t > 1 ? 1 : t; return t * t * (3 - 2 * t); }
int main()
{
    // One plant that lets h of the sun through, at every place from the camera outward. d: camera
    // distance (m); along: the map's metres per metre of ground (sine of the sun toward it, 1 across).
    const float sines[5] = { 0.1736f, 0.3420f, 0.7071f, 0.9063f, 1.f }, hs[4] = { 0.f, 0.25f, 0.5f, 1.f };
    for (float along : sines) for (float h : hs) for (int i = 20; i < 2000; i++)
    {
        float d = i, w = share_at(d * along / 256.f, 0.3f);
        // a broadleaf: whole in the map and in the rings
        float broad = plants(w, h, 1, h, 1), traced = plants(w, 1, h, h, 1);
        // the same through what direct_visibility returns
        float back = plants(w, raw(1 - w * (1 - h), w), 1, h, 1);
        float product = (1 - w * (1 - h)) * (h * (1 - w) + w); // the merged resolve
        // a conifer: its instance leaves the map at 300 to 420 m, its trace comes at 180 to 250 m
        float inst = 1 - step_(300, 420, d), st = step_(180, 250, d);
        float conifer = plants(w, 1 - inst * (1 - h), 1, 1, 1 - st * (1 - h));
        printf("sun %g %g %g %g %g %g %g %g %g\n", along, h, d, w, broad, traced, back, product, conifer);
    }
    // Where a leaf stands in the map, all round the sun, at both choices of the map's axes.
    const V3 suns[2] = { V3(-0.48f, -0.64f, 0.6f), V3(0.08f, 0.18f, 0.980408f) };
    for (const auto& s : suns) for (int i = 0; i < 200; i++)
    {
        // rings of 160 to 340 m round the sun's axis, at any depth along it
        V3 a = cross3(s, V3(0.6f, 0.f, 0.8f)), b = cross3(s, a);
        float u = i * 0.41f, m = 160.f + 20.f * (i % 10), k = 300.f * cosf(i * 1.9f);
        V3 p = a * (m * cosf(u)) + b * (m * sinf(u)) + s * k;
        Vector<float, 2> q = place(p, s);
        printf("place %g %g %g %g %g %g %.7g %.7g %g\n", s.x, s.y, s.z, p.x, p.y, p.z, q.x, q.y, share_at(q.x, q.y));
    }
    // The same radiance from everywhere, sky and land: a face gets exactly 1 of it.
    for (int t = -8; t <= 10; t++) for (int s = 0; s <= 10; s++) for (int o = 0; o <= 4; o++)
    {
        float v0 = 0.5f * (1 + t / 10.f), v = v0 * s / 10.f, on = o / 4.f;
        float both = (v0 + (1 - v0)) * (v / v0) + 1 - v; // ADR 0300 and 0171 merged as they are: sky and plain by the sky seen, plus the probes
        printf("around %g %g %g %g %g\n", v0, v, on, around(v0, 1 - v0, v, v0, 1, 1 - v, on), both);
    }
}
