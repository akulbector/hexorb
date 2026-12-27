//! Rendering a frame offscreen and saving it as a PNG.
use super::frame::RenderTarget;
use super::*;

impl Renderer {
    /// Render one frame offscreen and save it as a PNG.
    pub fn screenshot(&mut self, frame: &Frame, w: u32, h: u32, path: &str) -> Result<(), String> {
        autorelease_pool(|| self.screenshot_inner(frame, w, h, path))
    }

    fn screenshot_inner(&mut self, frame: &Frame, w: u32, h: u32, path: &str) -> Result<(), String> {
        let format = self.config.format;
        let reuse = self.offscreen_tex.is_some() && w == self.config.width && h == self.config.height;
        let tmp = (!reuse).then(|| {
            let t = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("shot"),
                size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            let v = t.create_view(&wgpu::TextureViewDescriptor::default());
            let (dt, dv) = depth_texture(&self.device, w, h);
            (t, v, dt, dv)
        });
        let bpr = (w * 4).div_ceil(256) * 256;
        let need = (bpr * h) as u64;
        if self.shot_read_buf.as_ref().is_none_or(|(cap, _)| *cap < need) {
            if let Some((_, old)) = self.shot_read_buf.take() {
                old.destroy();
            }
            let buf = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("shot buf"),
                size: need,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            self.shot_read_buf = Some((need, buf));
        }
        let mut enc = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        let (tex, view, dtex, dview) = match &tmp {
            Some((t, v, dt, dv)) => (t.clone(), v.clone(), dt.clone(), dv.clone()),
            None => (
                self.offscreen_tex.clone().unwrap(),
                self.offscreen_view.clone().unwrap(),
                self.depth_tex.clone(),
                self.depth_view.clone(),
            ),
        };
        self.encode(&mut enc, RenderTarget { color: &view, depth_tex: &dtex, depth: &dview, size: (w, h) }, frame, false);
        let (_, buf) = self.shot_read_buf.as_ref().unwrap();
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture: &tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo {
                buffer: buf,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(bpr), rows_per_image: Some(h) },
            },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        self.queue.submit([enc.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        buf.slice(..need).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        self.device.poll(wgpu::PollType::wait_indefinitely()).map_err(|e| format!("{e:?}"))?;
        rx.recv().map_err(|e| e.to_string())?.map_err(|e| format!("{e:?}"))?;
        let data = buf.slice(..need).get_mapped_range().map_err(|e| format!("{e:?}"))?;
        let bgra = matches!(format, wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb);
        let rgba = opaque_rgba(&data, w, h, bpr, bgra);
        drop(data);
        buf.unmap();
        if let Some((t, _, dt, _)) = tmp {
            t.destroy();
            dt.destroy();
        }
        write_png(path, w, h, &rgba)
    }
}

/// Rows of `bpr` bytes of 4-byte pixels, blue first when `bgra`, as
/// tightly packed opaque RGBA.
fn opaque_rgba(data: &[u8], w: u32, h: u32, bpr: u32, bgra: bool) -> Vec<u8> {
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        let row = &data[(y * bpr) as usize..(y * bpr + w * 4) as usize];
        for px in row.chunks(4) {
            if bgra {
                rgba.extend_from_slice(&[px[2], px[1], px[0], 255]);
            } else {
                rgba.extend_from_slice(&[px[0], px[1], px[2], 255]);
            }
        }
    }
    rgba
}

pub(crate) fn write_png(path: &str, w: u32, h: u32, rgba: &[u8]) -> Result<(), String> {
    let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(rgba).map_err(|e| e.to_string())
}
