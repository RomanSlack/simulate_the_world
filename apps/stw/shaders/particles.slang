// World-space analytic particles. Each trajectory is evaluated from an
// emitter address and integrated travel. No previous frame or respawn list.
struct ParticleFlight
{
    float3 position;
    float3 velocity;
    float age;
    float weight;
};

ParticleFlight particle_flight(float3 start, float3 direction, float3 side, float3 up,
                              float distance, float speed, float cycle, float offset,
                              float drag, float rise, float fall, float slope,
                              float sway, float phase)
{
    ParticleFlight p;
    float a = frac(distance * (drag / cycle) + offset);
    float arc = 4.*a*(1.-a);
    float angle = phase + 6.2831853*a;
    float lateral = sway * sin(angle);
    // Accelerate downwind after release. The derivative also determines
    // projected shutter length, including vertical and crosswind motion.
    float x = cycle * a * (.64 + .36*a);
    float dx = cycle * (.64 + .72*a);
    float h = rise*arc - fall*a*a + slope*x;
    float dh = 4.*rise*(1.-2.*a) - 2.*fall*a + slope*dx;
    float dy = lateral*4.*(1.-2.*a) + arc*sway*6.2831853*cos(angle);
    p.position = start + direction*x + side*(arc*lateral) + up*h;
    p.velocity = (direction*dx + side*dy + up*dh) * (speed * drag / cycle);
    p.age = a;
    p.weight = smoothstep(0.,.12,min(a,1.-a));
    return p;
}

// Project a moving sphere to a filtered line segment in pixel space.
// The quad only bounds the integral. No image is attached to the grain.
float4 particle_extent(float4 clip, float4 rate, float2 viewport, float shutter)
{
    float2 motion = (rate.xy - clip.xy*(rate.w/clip.w)) * (.25*shutter/clip.w) * viewport;
    float halfLength = length(motion);
    float2 axis = halfLength > .0001 ? motion/halfLength : float2(1.,0.);
    return float4(axis, min(halfLength, 10.), halfLength);
}

float particle_kernel(float2 uv, float halfLength, float radius)
{
    float2 q = float2(max(abs(uv.x)*(halfLength+radius)-halfLength,0.)/radius,uv.y);
    float r = saturate(1.-dot(q,q));
    return r*r;
}
