struct Params_std140_0
{
    @align(16) origin_0 : vec2<i32>,
    @align(8) seed_0 : u32,
    @align(4) size_0 : u32,
};

@binding(0) @group(0) var<uniform> params_0 : Params_std140_0;
@binding(1) @group(0) var<storage, read_write> heights_0 : array<f32>;

fn hash3_0( x_0 : u32,  y_0 : u32,  s_0 : u32) -> u32
{
    var h_0 : u32 = ((((x_0 * u32(2376512323)) ^ ((y_0 * u32(3625334849))))) ^ ((s_0 * u32(3407524639))));
    var h_1 : u32 = ((h_0 ^ (((h_0 >> (u32(16))))))) * u32(2146121005);
    var h_2 : u32 = ((h_1 ^ (((h_1 >> (u32(15))))))) * u32(2221713035);
    return (h_2 ^ (((h_2 >> (u32(16))))));
}

fn gradient_0( h_3 : u32) -> vec2<f32>
{
    return vec2<f32>(f32((h_3 & (u32(65535)))), f32((h_3 >> (u32(16))))) * vec2<f32>(3.0518043786287308e-05f) - vec2<f32>(1.0f);
}

fn corner_0( cell_0 : vec2<i32>,  offs_0 : vec2<i32>,  f_0 : vec2<f32>,  seed_1 : u32) -> f32
{
    var c_0 : vec2<i32> = cell_0 + offs_0;
    return dot(gradient_0(hash3_0(u32(c_0.x), u32(c_0.y), seed_1)), f_0 - vec2<f32>(offs_0));
}

fn gradient_noise_0( cell_1 : vec2<i32>,  f_1 : vec2<f32>,  seed_2 : u32) -> f32
{
    var u_0 : vec2<f32> = f_1 * f_1 * f_1 * (f_1 * (f_1 * vec2<f32>(6.0f) - vec2<f32>(15.0f)) + vec2<f32>(10.0f));
    var n00_0 : f32 = corner_0(cell_1, vec2<i32>(i32(0), i32(0)), f_1, seed_2);
    var n01_0 : f32 = corner_0(cell_1, vec2<i32>(i32(0), i32(1)), f_1, seed_2);
    var _S1 : f32 = u_0.x;
    var nx0_0 : f32 = n00_0 + (corner_0(cell_1, vec2<i32>(i32(1), i32(0)), f_1, seed_2) - n00_0) * _S1;
    return nx0_0 + (n01_0 + (corner_0(cell_1, vec2<i32>(i32(1), i32(1)), f_1, seed_2) - n01_0) * _S1 - nx0_0) * u_0.y;
}

@compute
@workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) id_0 : vec3<u32>)
{
    var _S2 : u32 = id_0.x;
    var _S3 : bool;
    if((_S2 >= (params_0.size_0)))
    {
        _S3 = true;
    }
    else
    {
        _S3 = ((id_0.y) >= (params_0.size_0));
    }
    if(_S3)
    {
        return;
    }
    var _S4 : vec2<i32> = params_0.origin_0 + vec2<i32>(id_0.xy);
    var o_0 : u32 = u32(0);
    var amp_0 : f32 = 1.0f;
    var h_4 : f32 = 0.0f;
    loop
    {
        if((o_0 < u32(8)))
        {
        }
        else
        {
            break;
        }
        var shift_0 : u32 = u32(10) - o_0;
        var period_0 : i32 = (i32(1) << (shift_0));
        var h_5 : f32 = h_4 + amp_0 * gradient_noise_0((_S4 >> (vec2<u32>(u32(i32(shift_0))))), vec2<f32>((_S4 & (vec2<i32>((period_0 - i32(1)))))) / vec2<f32>(f32(period_0)), params_0.seed_0 + o_0);
        var amp_1 : f32 = amp_0 * 0.5f;
        o_0 = o_0 + u32(1);
        amp_0 = amp_1;
        h_4 = h_5;
    }
    heights_0[id_0.y * params_0.size_0 + _S2] = h_4 * 1500.0f;
    return;
}

