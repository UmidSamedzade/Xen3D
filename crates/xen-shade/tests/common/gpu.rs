//! A bare compute runner for the tests.
#![allow(dead_code)]
use wgpu::util::DeviceExt;
pub struct Gpu { pub device: wgpu::Device, pub queue: wgpu::Queue, pub name: String }
fn block<T>(f: impl Future<Output = T>) -> T {
    let mut f = std::pin::pin!(f); let mut c = std::task::Context::from_waker(std::task::Waker::noop()); loop { if let std::task::Poll::Ready(v) = f.as_mut().poll(&mut c) { return v; } std::thread::yield_now(); }
}
impl Gpu {
    /// The first hardware adapter. None (said aloud) on machines without one.
    pub fn new() -> Option<Self> {
        let mut d = wgpu::InstanceDescriptor::new_without_display_handle(); d.backends = wgpu::Backends::VULKAN | wgpu::Backends::DX12 | wgpu::Backends::METAL; let i = wgpu::Instance::new(d);
        let mut a = block(i.enumerate_adapters(wgpu::Backends::all())); a.retain(|a| a.get_info().device_type != wgpu::DeviceType::Cpu); a.sort_by_key(|a| (a.get_info().device_type != wgpu::DeviceType::DiscreteGpu, a.get_info().backend != wgpu::Backend::Vulkan));
        let Some(a) = a.into_iter().next() else { println!("no GPU here: generated WGSL was only validated"); return None }; let name = format!("{} ({:?})", a.get_info().name, a.get_info().backend);
        let (device, queue) = block(a.request_device(&wgpu::DeviceDescriptor { required_limits: a.limits(), ..Default::default() })).unwrap(); Some(Self { device, queue, name })
    }
    /// Runs `main` over `n` invocations of 64; storage buffers 0.. are `inputs`, the last one receives `out` floats.
    pub fn run(&self, code: &str, inputs: &[&[u8]], out: usize, n: u32) -> Vec<f32> {
        let start = std::time::Instant::now(); let d = &self.device; let scope = d.push_error_scope(wgpu::ErrorFilter::Validation); let m = d.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(code.into()) });
        let p = d.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: None, layout: None, module: &m, entry_point: Some("main"), compilation_options: Default::default(), cache: None }); if let Some(e) = block(scope.pop()) { panic!("{e}"); } println!("pipeline of {} kB: {:.1} s", code.len() / 1024, start.elapsed().as_secs_f32());
        let mut b: Vec<_> = inputs.iter().map(|i| d.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: i, usage: wgpu::BufferUsages::STORAGE })).collect(); let size = out as u64 * 4;
        b.push(d.create_buffer(&wgpu::BufferDescriptor { label: None, size, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false })); let back = d.create_buffer(&wgpu::BufferDescriptor { label: None, size, usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let entries: Vec<_> = b.iter().enumerate().map(|(i, b)| wgpu::BindGroupEntry { binding: i as u32, resource: b.as_entire_binding() }).collect(); let g = d.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &p.get_bind_group_layout(0), entries: &entries });
        let mut e = d.create_command_encoder(&Default::default()); { let mut c = e.begin_compute_pass(&Default::default()); c.set_pipeline(&p); c.set_bind_group(0, &g, &[]); c.dispatch_workgroups(n.div_ceil(64), 1, 1); } e.copy_buffer_to_buffer(b.last().unwrap(), 0, &back, 0, size); self.queue.submit([e.finish()]);
        back.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap()); d.poll(wgpu::PollType::wait_indefinitely()).unwrap(); let v = back.slice(..).get_mapped_range().unwrap(); bytemuck::cast_slice(&v).to_vec()
    }
}
