//! GPU resources of the texture backend of the density (`shaders/cloud_field.slang`,
//! clouds-0006): the noise volume as a 3D texture, the whole snapshot as an 8-slice
//! `Rgba16Float` array, the CDF tables and the per-frame parameter words.
//!
//! VRAM: columns 1440 x 721 x 8 x 8 B = 66.4 MB, noise 8.4 MB, tables and params under 30 KB.

use glam::DVec3;
use stw_render_core::GpuContext;

use crate::density::CloudParams;
use crate::gpu::{PARAM_VEC4, param_words, table_floats};
use crate::noise::{CloudNoise, VOL_N};
use crate::orography::Orography;
use crate::snapshot::{N_LAYERS, NLAT, NLON, Snapshot};

/// Slices of the column texture (see cloud_field.slang).
pub const COLUMN_SLICES: u32 = 8;

/// f32 to IEEE binary16 bits, round to nearest even (finite inputs; overflow saturates to Inf).
pub fn f16_bits(x: f32) -> u16 {
    let b = x.to_bits();
    let sign = ((b >> 16) & 0x8000) as u16;
    let exp = ((b >> 23) & 0xff) as i32;
    let man = b & 0x7f_ffff;
    if exp == 0xff {
        return sign | 0x7c00 | if man != 0 { 0x200 } else { 0 };
    }
    let e = exp - 127 + 15;
    if e >= 31 {
        return sign | 0x7c00;
    }
    if e <= 0 {
        if e < -10 {
            return sign;
        }
        let m = man | 0x80_0000;
        let shift = (14 - e) as u32;
        let half = 1u32 << (shift - 1);
        let rest = m & ((1u32 << shift) - 1);
        let mut v = m >> shift;
        if rest > half || (rest == half && v & 1 == 1) {
            v += 1;
        }
        return sign | v as u16;
    }
    let mut v = ((e as u32) << 10) | (man >> 13);
    let rest = man & 0x1fff;
    if rest > 0x1000 || (rest == 0x1000 && v & 1 == 1) {
        v += 1;
    }
    sign | v as u16
}

/// Lowest base and highest top (m above the ellipsoid) of any cloud the snapshot can make:
/// the ray marcher's shell. The base is clamped at 0 (the ground ellipsoid).
pub fn shell_heights(s: &Snapshot) -> (f64, f64) {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for g in &s.layers {
        for k in 0..NLAT * NLON {
            let cloudy = (g.cover[k] > 0.0 || g.cover_lod0[k] > 0.0) && g.water_path_g_m2[k] > 0.0 && g.top_m[k] > g.base_m[k];
            if cloudy {
                lo = lo.min(g.base_m[k] as f64);
                hi = hi.max(g.top_m[k] as f64);
            }
        }
    }
    if !lo.is_finite() {
        return (0.0, 1.0);
    }
    (lo.max(0.0), hi.max(lo.max(0.0) + 1.0))
}

pub struct CloudField {
    upslope: bool,
    east_front: bool,
    pub noise: wgpu::Texture,
    pub noise_view: wgpu::TextureView,
    /// ADR 0098: the cellular puff volume (binding 37).
    pub puff_view: wgpu::TextureView,
    /// ADR 0098: terrain height over its surroundings (binding 38), 1 x 1 zero without the data.
    pub orography_view: wgpu::TextureView,
    /// ADR 0183: simulated cloud water (binding 39), 1 voxel without the data.
    pub library_view: wgpu::TextureView,
    library: Option<[f32; 2]>,
    pub columns: wgpu::Texture,
    pub columns_view: wgpu::TextureView,
    pub tables: wgpu::Buffer,
    pub params: wgpu::Buffer,
    pub noise_sampler: wgpu::Sampler,
    pub column_sampler: wgpu::Sampler,
    /// (lowest base, highest top), m above the ellipsoid.
    pub shell_m: (f64, f64),
    /// The same per snapshot cell, for the clipmap's vertical boxes (clouds-0010).
    pub cells: crate::clipmap::CellRange,
    pub vram_bytes: u64,
}

impl CloudField {
    /// Uploads the noise and the (calibrated) snapshot.
    pub fn new(gpu: &GpuContext, s: &Snapshot, noise: &CloudNoise) -> CloudField {
        let dev = &gpu.device;
        let n = VOL_N as u32;
        let volume = |label: &str, texels: &[u8]| {
            let t = dev.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d { width: n, height: n, depth_or_array_layers: n },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D3,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        gpu.queue.write_texture(
            t.as_image_copy(),
            texels,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4 * n), rows_per_image: Some(n) },
            t.size(),
        );
            t
        };
        let noise_tex = volume("clouds.noise", &noise.texels);
        let puff_view = volume("clouds.puffs", &noise.puffs).create_view(&Default::default());
        // The soundings that carry their own terrain or front keep their imposed cover.
        let ridge = s.id.starts_with("era5").then(Orography::load).flatten();
        let (side, texels) = ridge.as_ref().map_or((1, &[0u8; 2][..]), |o| (crate::orography::N as u32, &o.0[..]));
        let orography = dev.create_texture(&wgpu::TextureDescriptor {
            label: Some("clouds.orography"),
            size: wgpu::Extent3d { width: side, height: side, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        gpu.queue.write_texture(
            orography.as_image_copy(),
            texels,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(2 * side), rows_per_image: Some(side) },
            orography.size(),
        );
        let orography_view = orography.create_view(&Default::default());
        let library = crate::library::Library::load();
        let (wide, texels) = library.as_ref().map_or(([1, 1, 1], &[0u8][..]), |l| {
            ([l.clouds * crate::library::SIDE, crate::library::AGES * crate::library::SIDE, crate::library::TALL], &l.texels[..])
        });
        let water = dev.create_texture(&wgpu::TextureDescriptor {
            label: Some("clouds.library"),
            size: wgpu::Extent3d { width: wide[0], height: wide[1], depth_or_array_layers: wide[2] },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D3,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        gpu.queue.write_texture(
            water.as_image_copy(),
            texels,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(wide[0]), rows_per_image: Some(wide[1]) },
            water.size(),
        );
        let library_view = water.create_view(&Default::default());
        let columns = dev.create_texture(&wgpu::TextureDescriptor {
            label: Some("clouds.columns"),
            size: wgpu::Extent3d { width: NLON as u32, height: NLAT as u32, depth_or_array_layers: COLUMN_SLICES },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let nn = NLAT * NLON;
        // A regional experiment can use the spare alpha of slice 7 without
        // adding a binding or changing the global meteorological grid.
        let upslope = s.id == "wasatch-upslope";
        let mut z = vec![0f32; nn];
        if s.id == "wasatch-east" {
            for (k, weight) in z.iter_mut().enumerate() {
                *weight = crate::snapshot::front_node(k);
            }
        }
        if upslope {
            let root = std::env::var_os("STW_DATA").unwrap_or_else(|| "/data/stw".into());
            let file = std::path::PathBuf::from(root).join("derived/clouds/upslope/n40w112.f32");
            let bytes = std::fs::read(file).expect("prepare Wasatch DEM with clouds/tools/upslope/terrain.py");
            assert_eq!(bytes.len(), 720 * 720 * 4);
            for (row, dst) in bytes.chunks_exact(720 * 4).zip(z.chunks_exact_mut(NLON)) {
                for (src, h) in row.chunks_exact(4).zip(dst) {
                    *h = f32::from_le_bytes(src.try_into().unwrap());
                }
            }
        }
        for slice in 0..COLUMN_SLICES as usize {
            let (a, b, c, d): (&[f32], &[f32], &[f32], &[f32]) = if slice < 2 * N_LAYERS {
                let g = &s.layers[slice / 2];
                if slice % 2 == 0 {
                    (&g.cover_lod0, &g.cover, &g.noise_offset[0], &g.noise_offset[1])
                } else {
                    (&g.base_m, &g.top_m, &g.water_path_g_m2, &g.ice_fraction)
                }
            } else if slice == 6 {
                (&s.layers[0].wind_u, &s.layers[0].wind_v, &s.layers[1].wind_u, &s.layers[1].wind_v)
            } else {
                (&s.layers[2].wind_u, &s.layers[2].wind_v, &s.land, &z)
            };
            let mut texels = Vec::with_capacity(nn * 4);
            for k in 0..nn {
                texels.extend([a[k], b[k], c[k], d[k]].map(f16_bits));
            }
            gpu.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &columns,
                    mip_level: 0,
                    origin: wgpu::Origin3d { x: 0, y: 0, z: slice as u32 },
                    aspect: wgpu::TextureAspect::All,
                },
                bytemuck::cast_slice(&texels),
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(8 * NLON as u32), rows_per_image: Some(NLAT as u32) },
                wgpu::Extent3d { width: NLON as u32, height: NLAT as u32, depth_or_array_layers: 1 },
            );
        }
        let mut tables_data = table_floats(noise);
        if let Some(l) = &library {
            tables_data.extend(&l.meta);
        }
        let storage = |label: &str, size: u64| {
            dev.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let tables = storage("clouds.tables", (tables_data.len() * 4) as u64);
        gpu.queue.write_buffer(&tables, 0, bytemuck::cast_slice(&tables_data));
        // clouds-0011: a uniform buffer (cloud_field.slang reads it as ConstantBuffer).
        let params = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("clouds.params"),
            size: (PARAM_VEC4 * 16) as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = |label: &str, v: wgpu::AddressMode| {
            dev.create_sampler(&wgpu::SamplerDescriptor {
                label: Some(label),
                address_mode_u: wgpu::AddressMode::Repeat,
                address_mode_v: v,
                address_mode_w: wgpu::AddressMode::Repeat,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Nearest,
                ..Default::default()
            })
        };
        let noise_view = noise_tex.create_view(&Default::default());
        let columns_view = columns.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let vram_bytes = (n as u64).pow(3) * 8 + (nn as u64) * 8 * COLUMN_SLICES as u64 + (tables_data.len() * 4 + PARAM_VEC4 * 16) as u64;
        CloudField {
            upslope,
            east_front: s.id == "wasatch-east",
            noise: noise_tex,
            noise_view,
            puff_view,
            orography_view,
            library_view,
            library: library.map(|l| [l.clouds as f32, l.voxel_m]),
            columns,
            columns_view,
            tables,
            params,
            noise_sampler: sampler("clouds.noise_sampler", wgpu::AddressMode::Repeat),
            column_sampler: sampler("clouds.column_sampler", wgpu::AddressMode::ClampToEdge),
            shell_m: shell_heights(s),
            cells: crate::clipmap::CellRange::from_snapshot(s),
            vram_bytes,
        }
    }

    /// Writes the per-frame parameter words: anchor (the camera) and time since the snapshot.
    pub fn write_params(&self, gpu: &GpuContext, anchor: DVec3, dt_s: f64, p: &CloudParams, noise: &CloudNoise) {
        let mut w = param_words(anchor, dt_s, (0, 0, NLAT, NLON), p, noise);
        if let Some(l) = self.library {
            w[13..15].copy_from_slice(&l.map(f32::to_bits));
        }
        if self.upslope {
            // West and north tile edges in degrees, inflow altitude in metres.
            w[29..32].copy_from_slice(&[(-112.0_f32), 41.0, 1300.0].map(f32::to_bits));
        }
        if self.east_front {
            w[29] = crate::snapshot::EAST_FRONT_LON.to_bits();
            w[30] = (crate::snapshot::EAST_FRONT_LAT as f32).to_bits();
        }
        gpu.queue.write_buffer(&self.params, 0, bytemuck::cast_slice(&w));
    }

    /// Layout entries of bindings 0 to 5 (cloud_field.slang).
    pub fn layout_entries(visibility: wgpu::ShaderStages) -> Vec<wgpu::BindGroupLayoutEntry> {
        let storage = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        };
        let tex = |binding, view_dimension| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension, multisampled: false },
            count: None,
        };
        let sampler = |binding| wgpu::BindGroupLayoutEntry { binding, visibility, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None };
        let uniform = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        };
        vec![
            uniform(0),
            tex(1, wgpu::TextureViewDimension::D3),
            storage(2),
            tex(3, wgpu::TextureViewDimension::D2Array),
            sampler(4),
            sampler(5),
            tex(37, wgpu::TextureViewDimension::D3),
            tex(38, wgpu::TextureViewDimension::D2),
            tex(39, wgpu::TextureViewDimension::D3),
        ]
    }

    /// Bind group entries for [`CloudField::layout_entries`].
    pub fn bind_entries(&self) -> Vec<wgpu::BindGroupEntry<'_>> {
        vec![
            wgpu::BindGroupEntry { binding: 0, resource: self.params.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&self.noise_view) },
            wgpu::BindGroupEntry { binding: 2, resource: self.tables.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&self.columns_view) },
            wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(&self.noise_sampler) },
            wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(&self.column_sampler) },
            wgpu::BindGroupEntry { binding: 37, resource: wgpu::BindingResource::TextureView(&self.puff_view) },
            wgpu::BindGroupEntry { binding: 38, resource: wgpu::BindingResource::TextureView(&self.orography_view) },
            wgpu::BindGroupEntry { binding: 39, resource: wgpu::BindingResource::TextureView(&self.library_view) },
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::f16_bits;

    #[test]
    fn f16_conversion() {
        for (x, b) in [(0.0f32, 0x0000u16), (1.0, 0x3c00), (-2.0, 0xc000), (65504.0, 0x7bff), (1e6, 0x7c00), (6.1035156e-5, 0x0400), (5.9604645e-8, 0x0001), (0.33325195, 0x3555)] {
            assert_eq!(f16_bits(x), b, "{x}");
        }
        // round to nearest even at the halfway point between 1.0 and the next f16
        assert_eq!(f16_bits(1.0 + 0.5 / 1024.0), 0x3c00);
        assert_eq!(f16_bits(1.0 + 1.5 / 1024.0), 0x3c02);
    }
}
