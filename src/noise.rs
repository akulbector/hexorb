//! Small 3D gradient noise and hash helpers.

use glam::Vec4;

pub struct Perlin {
    perm: [u8; 512],
}

#[inline(always)]
fn fade(t: f32) -> f32 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

#[inline(always)]
fn fade4(t: Vec4) -> Vec4 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

const GRAD: [[f32; 3]; 16] = [
    [1.0, 1.0, 0.0],
    [-1.0, 1.0, 0.0],
    [1.0, -1.0, 0.0],
    [-1.0, -1.0, 0.0],
    [1.0, 0.0, 1.0],
    [-1.0, 0.0, 1.0],
    [1.0, 0.0, -1.0],
    [-1.0, 0.0, -1.0],
    [0.0, 1.0, 1.0],
    [0.0, -1.0, 1.0],
    [0.0, 1.0, -1.0],
    [0.0, -1.0, -1.0],
    [1.0, 1.0, 0.0],
    [0.0, -1.0, 1.0],
    [-1.0, 1.0, 0.0],
    [0.0, -1.0, -1.0],
];

#[inline(always)]
fn grad(h: u8, x: f32, y: f32, z: f32) -> f32 {
    let g = GRAD[(h & 15) as usize];
    g[0] * x + g[1] * y + g[2] * z
}

impl Perlin {
    pub fn new(seed: u64) -> Self {
        let mut p: Vec<u8> = (0..=255).collect();
        let mut s = seed ^ 0x9E37_79B9_7F4A_7C15;
        for i in (1..256).rev() {
            s = splitmix(s);
            let j = (s % (i as u64 + 1)) as usize;
            p.swap(i, j);
        }
        let mut perm = [0u8; 512];
        for i in 0..512 {
            perm[i] = p[i & 255];
        }
        Perlin { perm }
    }

    #[inline(always)]
    pub fn noise(&self, x: f32, y: f32, z: f32) -> f32 {
        let xi = x.floor();
        let yi = y.floor();
        let zi = z.floor();
        let (xf, yf, zf) = (x - xi, y - yi, z - zi);
        let (xi, yi, zi) = ((xi as i32 & 255) as usize, (yi as i32 & 255) as usize, (zi as i32 & 255) as usize);
        let p = &self.perm;
        let (u, v, w) = (fade(xf), fade(yf), fade(zf));
        let a = p[xi] as usize + yi;
        let aa = p[a] as usize + zi;
        let ab = p[a + 1] as usize + zi;
        let b = p[xi + 1] as usize + yi;
        let ba = p[b] as usize + zi;
        let bb = p[b + 1] as usize + zi;
        let lerp = |t: f32, a: f32, b: f32| a + t * (b - a);
        lerp(
            w,
            lerp(
                v,
                lerp(u, grad(p[aa], xf, yf, zf), grad(p[ba], xf - 1.0, yf, zf)),
                lerp(u, grad(p[ab], xf, yf - 1.0, zf), grad(p[bb], xf - 1.0, yf - 1.0, zf)),
            ),
            lerp(
                v,
                lerp(u, grad(p[aa + 1], xf, yf, zf - 1.0), grad(p[ba + 1], xf - 1.0, yf, zf - 1.0)),
                lerp(
                    u,
                    grad(p[ab + 1], xf, yf - 1.0, zf - 1.0),
                    grad(p[bb + 1], xf - 1.0, yf - 1.0, zf - 1.0),
                ),
            ),
        )
    }

    /// Evaluate 3D Perlin noise for 4 points simultaneously using Vec4 SIMD.
    #[inline(always)]
    pub fn noise4(&self, x: Vec4, y: Vec4, z: Vec4) -> Vec4 {
        let xi = x.floor();
        let yi = y.floor();
        let zi = z.floor();
        let xf = x - xi;
        let yf = y - yi;
        let zf = z - zi;
        let u = fade4(xf);
        let v = fade4(yf);
        let w = fade4(zf);
        let xi_a = xi.to_array();
        let yi_a = yi.to_array();
        let zi_a = zi.to_array();
        let p = &self.perm;
        let mut h = [[0u8; 4]; 8];
        for lane in 0..4 {
            let lx = (xi_a[lane] as i32 & 255) as usize;
            let ly = (yi_a[lane] as i32 & 255) as usize;
            let lz = (zi_a[lane] as i32 & 255) as usize;
            let a = p[lx] as usize + ly;
            let aa = p[a] as usize + lz;
            let ab = p[a + 1] as usize + lz;
            let b = p[lx + 1] as usize + ly;
            let ba = p[b] as usize + lz;
            let bb = p[b + 1] as usize + lz;
            h[0][lane] = p[aa];
            h[1][lane] = p[ba];
            h[2][lane] = p[ab];
            h[3][lane] = p[bb];
            h[4][lane] = p[aa + 1];
            h[5][lane] = p[ba + 1];
            h[6][lane] = p[ab + 1];
            h[7][lane] = p[bb + 1];
        }
        let g4 = |hs: [u8; 4], dx: Vec4, dy: Vec4, dz: Vec4| -> Vec4 {
            let g0 = GRAD[(hs[0] & 15) as usize];
            let g1 = GRAD[(hs[1] & 15) as usize];
            let g2 = GRAD[(hs[2] & 15) as usize];
            let g3 = GRAD[(hs[3] & 15) as usize];
            let gx = Vec4::new(g0[0], g1[0], g2[0], g3[0]);
            let gy = Vec4::new(g0[1], g1[1], g2[1], g3[1]);
            let gz = Vec4::new(g0[2], g1[2], g2[2], g3[2]);
            gx * dx + gy * dy + gz * dz
        };
        let xf1 = xf - 1.0;
        let yf1 = yf - 1.0;
        let zf1 = zf - 1.0;
        let lerp4 = |t: Vec4, a: Vec4, b: Vec4| a + t * (b - a);
        let x00 = lerp4(u, g4(h[0], xf, yf, zf), g4(h[1], xf1, yf, zf));
        let x10 = lerp4(u, g4(h[2], xf, yf1, zf), g4(h[3], xf1, yf1, zf));
        let x01 = lerp4(u, g4(h[4], xf, yf, zf1), g4(h[5], xf1, yf, zf1));
        let x11 = lerp4(u, g4(h[6], xf, yf1, zf1), g4(h[7], xf1, yf1, zf1));
        lerp4(w, lerp4(v, x00, x10), lerp4(v, x01, x11))
    }

    /// Fractal noise, roughly in [-1, 1].
    #[inline(always)]
    pub fn fbm(&self, x: f32, y: f32, z: f32, octaves: u32) -> f32 {
        let mut sum = 0.0;
        let mut amp = 1.0;
        let mut freq = 1.0;
        let mut norm = 0.0;
        for i in 0..octaves {
            let o = i as f32 * 17.13;
            sum += amp * self.noise(x * freq + o, y * freq - o, z * freq + o * 0.5);
            norm += amp;
            amp *= 0.5;
            freq *= 2.0;
        }
        sum / norm * 1.6
    }

    /// 4-wide SIMD fractal noise matching `fbm`.
    #[inline(always)]
    pub fn fbm4(&self, x: Vec4, y: Vec4, z: Vec4, octaves: u32) -> Vec4 {
        let mut sum = Vec4::ZERO;
        let mut amp = 1.0f32;
        let mut freq = 1.0f32;
        let mut norm = 0.0f32;
        for i in 0..octaves {
            let o = i as f32 * 17.13;
            sum += self.noise4(x * freq + o, y * freq - o, z * freq + o * 0.5) * amp;
            norm += amp;
            amp *= 0.5;
            freq *= 2.0;
        }
        sum * (1.6 / norm)
    }
}

#[inline(always)]
pub fn splitmix(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

/// Hash of integer coordinates to [0, 1).
#[inline(always)]
pub fn hash01(a: i64, b: i64, c: i64, seed: u64) -> f32 {
    let h = splitmix(
        seed ^ (a as u64).wrapping_mul(0x8CB9_2BA7_2F3D_8DD7)
            ^ (b as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
            ^ (c as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F),
    );
    (h >> 40) as f32 / (1u64 << 24) as f32
}
