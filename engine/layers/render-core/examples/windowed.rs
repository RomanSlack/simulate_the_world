//! Windowed smoke test: a window, the reference device created against its surface, a
//! frame graph with a busy compute pass and a clear of the swapchain image, presented
//! for 240 frames. Prints the GPU timings the graph delivers.
//!
//! ```sh
//! cargo run --release -p stw-render-core --features windowed-example --example windowed
//! ```

use std::sync::Arc;

use stw_render_core::testing::BusyPass;
use stw_render_core::{
    ColorTarget, ContextDesc, FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, RasterTargets,
    ResourceId, WindowSurface, register_pass,
};
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::{Window, WindowId};

const COLOR: ResourceId = ResourceId::Shared("present.color");
const WORK: ResourceId = ResourceId::Shared("example.work");
const FRAMES: u32 = 240;

/// Clears the swapchain image (stand-in for the post/present chain).
struct Clear;
impl Pass for Clear {
    fn desc(&self) -> PassDesc {
        static TARGETS: [ColorTarget; 1] =
            [ColorTarget { id: COLOR, clear: Some(wgpu::Color { r: 0.05, g: 0.12, b: 0.25, a: 1.0 }) }];
        PassDesc {
            name: "present.clear",
            kind: PassKind::Raster(RasterTargets { color: &TARGETS, depth: None }),
            reads: &[],
            writes: &[],
            max_dispatches: 0,
        }
    }
    fn record(&mut self, _ctx: &mut PassContext) {}
}

struct State {
    window: Arc<Window>,
    gpu: GpuContext,
    surface: WindowSurface<'static>,
    graph: FrameGraph,
    frames: u32,
}

#[derive(Default)]
struct App {
    state: Option<State>,
}

impl ApplicationHandler for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.state.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("stw-render-core windowed")
            .with_inner_size(winit::dpi::PhysicalSize::new(1280, 720));
        let window = Arc::new(el.create_window(attrs).expect("window"));
        let size = window.inner_size();
        let (gpu, surface) =
            GpuContext::windowed(window.clone(), size.width, size.height, &ContextDesc::reference()).expect("device");
        eprintln!(
            "windowed device: {} ({:?}), surface {:?} {}x{} {:?}",
            gpu.adapter_info.name,
            gpu.adapter_info.backend,
            surface.config.format,
            surface.config.width,
            surface.config.height,
            surface.config.present_mode
        );
        let mut graph = FrameGraph::new(&gpu, 8);
        BusyPass::import_buffer(&mut graph, &gpu, WORK, 1 << 18);
        register_pass(&mut graph, Box::new(BusyPass::new(&gpu, "example.busy", WORK, &[], &[WORK], 1 << 18, 256)));
        register_pass(&mut graph, Box::new(Clear));
        window.request_redraw();
        self.state = Some(State { window, gpu, surface, graph, frames: 0 });
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let Some(s) = self.state.as_mut() else { return };
        match event {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::RedrawRequested => {
                let frame = match s.surface.surface.get_current_texture() {
                    wgpu::CurrentSurfaceTexture::Success(t) | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
                    other => {
                        eprintln!("skipping frame: {other:?}");
                        s.window.request_redraw();
                        return;
                    }
                };
                s.graph.import_texture(COLOR, frame.texture.clone());
                s.graph.run_frame(&s.gpu).expect("frame");
                s.gpu.queue.present(frame);
                for t in s.graph.drain_timings() {
                    if t.frame_index % 60 == 0 {
                        eprintln!(
                            "frame {}: gpu {:.3} ms, passes {:?}, cpu record {:.3} ms",
                            t.frame_index, t.gpu_ms_total, t.passes, t.cpu_ms_record
                        );
                    }
                }
                s.frames += 1;
                if s.frames >= FRAMES {
                    s.graph.finish(&s.gpu);
                    let errors = s.gpu.take_errors();
                    eprintln!("presented {} frames, validation errors: {errors:?}", s.frames);
                    el.exit();
                } else {
                    s.window.request_redraw();
                }
            }
            _ => {}
        }
    }
}

fn main() {
    let event_loop = EventLoop::new().expect("event loop");
    event_loop.run_app(&mut App::default()).expect("run");
}
