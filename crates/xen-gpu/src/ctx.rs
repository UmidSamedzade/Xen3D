//! The one shared device: creation, error capture, memory budget, transfers.
use std::sync::{Arc, Mutex, MutexGuard, RwLock, atomic::{AtomicBool, Ordering}, mpsc};
use std::time::Duration;
use wgpu::{BufferUsages as U, Features as F};
use xen_core::{Result, XenError};

/// What `available()` found.
#[derive(Clone, Debug, PartialEq)]
pub struct GpuInfo {
    pub name: String, pub backend: String, pub driver: String,
    /// Hardware ray queries: needed by `render` and `bake`, not by the preview.
    pub ray_query: bool,
    /// Bytes of video memory, and how many of them this process may still take now. 0 when the driver does not say.
    pub memory: u64, pub memory_free: u64,
}

pub(crate) struct Ctx {
    pub device: wgpu::Device, pub queue: wgpu::Queue, pub info: GpuInfo, pub limits: wgpu::Limits, pub features: F,
    pub adapter: wgpu::Adapter,
    errors: Arc<Mutex<Vec<String>>>, lost: Arc<AtomicBool>,
    job: Mutex<()>,
    /// What windows make their surfaces from.
    pub instance: wgpu::Instance,
    pub pipes: crate::preview::PipeCache,
    kernels: Mutex<std::collections::HashMap<u128, wgpu::ComputePipeline>>,
    /// Working memory of finished jobs, for the next one: making and clearing it takes longer than a small bake.
    spare: Mutex<Vec<wgpu::Buffer>>,
    /// Trees of shapes met lately, by the shape itself, which stays alive so that its address means nothing else; the last used comes last.
    shapes: Mutex<Vec<(Arc<xen_render::geom::Geom>, wgpu::Blas)>>,
    pub cache: Option<wgpu::PipelineCache>, cache_file: Option<std::path::PathBuf>, cache_dirty: AtomicBool,
}

static CTX: RwLock<Option<Arc<Ctx>>> = RwLock::new(None);

/// The device if it can run the path tracer, or why not.
pub fn traces() -> Result<GpuInfo> {
    let g = available()?; if g.ray_query { Ok(g) } else { Err(XenError::unsupported(format!("path tracing on {}: it has no hardware ray queries", g.name))) }
}
/// The device in use, if there is one: previews run on any, the path tracer needs `traces`.
pub fn available() -> Result<GpuInfo> { let c = ctx()?; let (memory, memory_free) = c.memory(); Ok(GpuInfo { memory, memory_free, ..c.info.clone() }) }

/// Opens the device on first use; reopens it after a device loss.
pub(crate) fn ctx() -> Result<Arc<Ctx>> {
    let live = |c: &Option<Arc<Ctx>>| c.as_ref().filter(|c| !c.lost.load(Ordering::Relaxed)).cloned();
    if let Some(c) = live(&CTX.read().unwrap_or_else(|e| e.into_inner())) { return Ok(c); }
    let mut w = CTX.write().unwrap_or_else(|e| e.into_inner());
    if let Some(c) = live(&w) { return Ok(c); }
    let c = Arc::new(Ctx::open()?);
    *w = Some(c.clone());
    Ok(c)
}

/// Polls a future that wgpu resolves without needing a waker.
fn block<T>(f: impl Future<Output = T>) -> T {
    let mut f = std::pin::pin!(f);
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    loop { if let std::task::Poll::Ready(v) = f.as_mut().poll(&mut cx) { return v; } std::thread::sleep(Duration::from_micros(200)); }
}

/// XEN3D_CACHE_DIR, else the system's cache folder for this user.
pub fn cache_dir() -> Option<std::path::PathBuf> {
    let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(std::path::PathBuf::from);
    var("XEN3D_CACHE_DIR").or_else(|| if cfg!(windows) { var("LOCALAPPDATA") } else { var("XDG_CACHE_HOME").or_else(|| Some(var("HOME")?.join(".cache"))) }.map(|d| d.join("xen3d")))
}
fn checksum(d: &[u8]) -> [u8; 8] { d.chunks(8).fold(0xcbf29ce484222325u64 ^ d.len() as u64, |h, c| { let mut w = [0; 8]; w[..c.len()].copy_from_slice(c); (h ^ u64::from_le_bytes(w)).wrapping_mul(0x9E3779B97F4A7C15).rotate_left(29) }).to_le_bytes() }
fn seal(mut d: Vec<u8>) -> Vec<u8> { let s = checksum(&d); d.extend(s); d }
fn unseal(mut d: Vec<u8>) -> Option<Vec<u8>> { let at = d.len().checked_sub(8)?; let s = d.split_off(at); (s == checksum(&d)).then_some(d) }

/// Writes a cache file in one go. Failing to save only costs time on the next start, so errors are not reported.
fn store(f: &std::path::Path, d: Vec<u8>) { let tmp = f.with_extension(format!("tmp{}", std::process::id())); if f.parent().is_some_and(|p| std::fs::create_dir_all(p).is_ok()) && std::fs::write(&tmp, d).is_ok() && std::fs::rename(&tmp, f).is_err() { let _ = std::fs::remove_file(&tmp); } }
/// Deletes the oldest files of our own cache folder when there are more than `most`.
fn prune(dir: &std::path::Path, most: usize) {
    let Ok(d) = std::fs::read_dir(dir) else { return }; let mut v: Vec<_> = d.flatten().filter_map(|e| Some((e.metadata().ok().filter(|m| m.is_file())?.modified().ok()?, e.path()))).collect(); if v.len() <= most { return; }
    v.sort(); for (_, p) in &v[..v.len() - most * 3 / 4] { let _ = std::fs::remove_file(p); }
}

/// A pipeline cache holding `data`, which must come from `unseal`.
fn open_cache(device: &wgpu::Device, data: Option<&[u8]>) -> wgpu::PipelineCache {
    // SAFETY: the bytes carry our checksum, so they are what `get_data` returned earlier for this adapter (its key is in the file's path); wgpu checks its own header too and falls back to an empty cache.
    unsafe { device.create_pipeline_cache(&wgpu::PipelineCacheDescriptor { label: None, data, fallback: true }) }
}

impl Ctx {
    fn open() -> Result<Self> {
        // Vulkan alone first: starting the other backends too costs a tenth of a second or more.
        let find = |b: wgpu::Backends| {
            let mut d = wgpu::InstanceDescriptor::new_without_display_handle();
            d.backends = b; d.flags = wgpu::InstanceFlags::empty().with_env();
            // Allocation fails with an error we can report, well before the desktop starves.
            d.memory_budget_thresholds = wgpu::MemoryBudgetThresholds { for_resource_creation: Some(95), for_device_loss: None };
            let i = wgpu::Instance::new(d); let a = block(i.enumerate_adapters(b)); a.into_iter().map(|a| (i.clone(), a)).collect::<Vec<_>>()
        };
        let soft = |a: &wgpu::Adapter| matches!(a.get_info().device_type, wgpu::DeviceType::Cpu); let usable = |a: &wgpu::Adapter| a.features().contains(F::TEXTURE_BINDING_ARRAY | F::IMMEDIATES);
        let mut all = find(wgpu::Backends::VULKAN);
        if !all.iter().any(|a| usable(&a.1) && !soft(&a.1)) { all.extend(find(wgpu::Backends::DX12 | wgpu::Backends::METAL)); }
        all.retain(|a| usable(&a.1));
        // A driver that draws on the processor (Mesa's lavapipe on servers) is good enough for previews and comes last.
        let rank = |a: &wgpu::Adapter| (!soft(a), a.features().contains(F::EXPERIMENTAL_RAY_QUERY), a.get_info().device_type == wgpu::DeviceType::DiscreteGpu, a.get_info().backend == wgpu::Backend::Vulkan);
        let (instance, adapter) = all.into_iter().max_by_key(|a| rank(&a.1)).ok_or_else(|| XenError::unsupported("GPU work on this machine: no Vulkan, DirectX 12 or Metal driver was found. Final pictures can use the CPU (`--engine cpu`); previews and sheets need a driver: install the graphics card's, or on a machine without one Mesa's software Vulkan (Debian and Ubuntu: `apt install mesa-vulkan-drivers`)"))?;
        let want = F::TEXTURE_BINDING_ARRAY | F::SAMPLED_TEXTURE_AND_STORAGE_BUFFER_ARRAY_NON_UNIFORM_INDEXING | F::PARTIALLY_BOUND_BINDING_ARRAY | F::IMMEDIATES | F::FLOAT32_FILTERABLE | F::TIMESTAMP_QUERY | F::TIMESTAMP_QUERY_INSIDE_PASSES | F::TIMESTAMP_QUERY_INSIDE_ENCODERS | F::EXPERIMENTAL_RAY_QUERY | F::PIPELINE_CACHE | F::SUBGROUP;
        let mut features = adapter.features() & want; if soft(&adapter) { features.remove(F::EXPERIMENTAL_RAY_QUERY); } // the CPU path tracer is much faster than a pretended GPU
        let i = adapter.get_info();
        // SAFETY: opting in to experimental features only accepts that wgpu's ray-query support may have bugs; there is no memory contract to uphold.
        let experimental_features = unsafe { wgpu::ExperimentalFeatures::enabled() };
        let (device, queue) = block(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("xen-gpu"), required_features: features, required_limits: adapter.limits(), experimental_features,
            memory_hints: wgpu::MemoryHints::MemoryUsage, ..Default::default()
        })).map_err(|e| XenError::unsupported(format!("the GPU '{}' could not be opened ({e}); use the CPU renderer", i.name)))?;
        let errors = Arc::new(Mutex::new(vec![])); let lost = Arc::new(AtomicBool::new(false));
        let (e, l) = (errors.clone(), lost.clone());
        device.on_uncaptured_error(Arc::new(move |x: wgpu::Error| {
            let text = match &x { wgpu::Error::OutOfMemory { .. } => "out of video memory".to_string(), _ => x.to_string() };
            e.lock().unwrap_or_else(|e| e.into_inner()).push(text);
        }));
        device.set_device_lost_callback(move |_, _| l.store(true, Ordering::Relaxed));
        let cache_file = features.contains(F::PIPELINE_CACHE).then(|| wgpu::util::pipeline_cache_key(&i)).flatten().and_then(|k| Some(cache_dir()?.join(k)));
        let cache = features.contains(F::PIPELINE_CACHE).then(|| open_cache(&device, cache_file.as_ref().and_then(|f| unseal(std::fs::read(f).ok()?)).as_deref()));
        let info = GpuInfo { name: i.name, backend: format!("{:?}", i.backend), driver: i.driver_info, ray_query: features.contains(F::EXPERIMENTAL_RAY_QUERY), memory: 0, memory_free: 0 };
        Ok(Self { limits: device.limits(), device, queue, info, features, instance, adapter, errors, lost, job: Mutex::new(()), pipes: Default::default(), kernels: Default::default(), spare: Default::default(), shapes: Default::default(), cache, cache_file, cache_dirty: AtomicBool::new(false) })
    }

    /// Runs one GPU job at a time and turns whatever wgpu reported meanwhile into an error.
    pub fn job<T>(&self, f: impl FnOnce() -> Result<T>) -> Result<T> {
        let _one: MutexGuard<()> = self.job.lock().unwrap_or_else(|e| e.into_inner());
        self.errors.lock().unwrap_or_else(|e| e.into_inner()).clear();
        let r = f();
        // Pipelines made while something failed may be broken: make them again next time.
        self.check().inspect_err(|_| { self.pipes.clear(); self.spare.lock().unwrap_or_else(|e| e.into_inner()).clear(); self.shapes.lock().unwrap_or_else(|e| e.into_inner()).clear(); self.kernels.lock().unwrap_or_else(|e| e.into_inner()).clear(); })?;
        self.save_cache();
        r
    }
    /// Call after creating a pipeline: the compiled form is then written to disk when the job ends.
    pub fn pipelines_changed(&self) { self.cache_dirty.store(true, Ordering::Relaxed); }
    /// A compute pipeline for the entry point `main`, kept for the life of the device by the text of its source.
    pub fn kernel(&self, label: &str, src: &str, layout: &wgpu::PipelineLayout) -> wgpu::ComputePipeline {
        let part = |salt: u64| { let mut h = std::hash::DefaultHasher::new(); std::hash::Hash::hash(&(salt, src), &mut h); std::hash::Hasher::finish(&h) as u128 }; let key = part(1) << 64 | part(2);
        if let Some(p) = self.kernels.lock().unwrap_or_else(|e| e.into_inner()).get(&key) { return p.clone(); }
        let t = std::time::Instant::now();
        // A cache file for each kernel: programs running side by side cannot overwrite what the other compiled.
        let file = self.cache_file.as_ref().map(|f| f.with_extension("kernels").join(format!("{key:032x}"))); let old = file.as_ref().and_then(|f| unseal(std::fs::read(f).ok()?)); let cache = file.as_ref().map(|_| open_cache(&self.device, old.as_deref()));
        let m = self.shader_trusted(label, src); let p = self.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some(label), layout: Some(layout), module: &m, entry_point: Some("main"), compilation_options: wgpu::PipelineCompilationOptions { zero_initialize_workgroup_memory: false, ..Default::default() }, cache: cache.as_ref() });
        if std::env::var_os("XEN_GPU_PROFILE").is_some() { eprintln!("compiled {label} in {:.2?} ({} bytes{})", t.elapsed(), src.len(), if old.is_some() { ", cached" } else { "" }); }
        if let (Some(f), Some(c), None) = (&file, &cache, &old) && let Some(d) = c.get_data() { store(f, seal(d)); if let Some(d) = f.parent() { prune(d, 512); } }
        self.kernels.lock().unwrap_or_else(|e| e.into_inner()).insert(key, p.clone()); p
    }
    fn save_cache(&self) {
        if !self.cache_dirty.swap(false, Ordering::Relaxed) { return; }
        let (Some(c), Some(f)) = (&self.cache, &self.cache_file) else { return };
        let Some(d) = c.get_data() else { return };
        store(f, seal(d));
    }
    /// The first error since the job began, if any.
    pub fn check(&self) -> Result<()> {
        let e = self.errors.lock().unwrap_or_else(|e| e.into_inner());
        if self.lost.load(Ordering::Relaxed) { return Err(XenError::invalid(format!("the GPU device was lost (driver reset or out of memory){}; retry, or use the CPU renderer", e.first().map(|e| format!(": {e}")).unwrap_or_default()))); }
        match e.first() { Some(m) if m == "out of video memory" => Err(XenError::invalid(format!("out of video memory on {}; lower the resolution or texture sizes, or use the CPU renderer", self.info.name))), Some(m) => Err(XenError::invalid(format!("GPU error: {m}"))), None => Ok(()) }
    }

    /// (total, free now) bytes of the largest device-local heap; zeros when unknown.
    pub fn memory(&self) -> (u64, u64) {
        // SAFETY: the guard keeps the hal adapter alive for this block; only read-only property queries are made with its handles.
        unsafe {
            let Some(a) = self.adapter.as_hal::<wgpu::hal::api::Vulkan>() else { return (0, 0) };
            let mut budget = ash::vk::PhysicalDeviceMemoryBudgetPropertiesEXT::default();
            let mut p = ash::vk::PhysicalDeviceMemoryProperties2::default().push_next(&mut budget);
            a.shared_instance().raw_instance().get_physical_device_memory_properties2(a.raw_physical_device(), &mut p);
            let mp = p.memory_properties;
            let Some(h) = (0..mp.memory_heap_count as usize).filter(|&i| mp.memory_heaps[i].flags.contains(ash::vk::MemoryHeapFlags::DEVICE_LOCAL)).max_by_key(|&i| mp.memory_heaps[i].size) else { return (0, 0) };
            let total = mp.memory_heaps[h].size;
            // An unfilled budget means the driver lacks the extension.
            let free = if budget.heap_budget[h] == 0 { total } else { budget.heap_budget[h].saturating_sub(budget.heap_usage[h]) };
            (total, free)
        }
    }
    /// As `memory`, counting what is kept for later jobs as free.
    pub fn room(&self) -> (u64, u64) { let (total, free) = self.memory(); (total, free + self.spare.lock().unwrap_or_else(|e| e.into_inner()).iter().map(|b| b.size()).sum::<u64>()) }
    /// Refuses a job that would not fit, before anything is uploaded.
    pub fn need(&self, bytes: u64, what: &str) -> Result<()> {
        let (total, mut free) = self.memory(); if total != 0 && bytes + bytes / 16 >= free { self.tidy()?; free = self.memory().1; }
        if total == 0 || bytes + bytes / 16 < free { return Ok(()); }
        let gb = |b: u64| b as f64 / (1u64 << 30) as f64;
        Err(XenError::invalid(format!("{what} needs {:.2} GB of video memory, but {} has {:.2} GB free of {:.2} GB; use smaller textures or a lower resolution, close other GPU programs, or use the CPU renderer", gb(bytes), self.info.name, gb(free), gb(total))))
    }

    pub fn buffer(&self, label: &str, data: &[u8], usage: U) -> Result<wgpu::Buffer> {
        // Bindings may not be empty, and sizes are multiples of 4.
        let size = (data.len() as u64).next_multiple_of(4).max(256);
        let b = self.empty(label, size, usage | U::COPY_DST)?;
        // Chunked, so staging memory stays small.
        for (i, c) in data.chunks(64 << 20).enumerate() {
            let at = (i as u64) * (64 << 20);
            if c.len() % 4 == 0 { self.queue.write_buffer(&b, at, c); } else { let mut c = c.to_vec(); c.resize(c.len().next_multiple_of(4), 0); self.queue.write_buffer(&b, at, &c); }
            if data.len() > 64 << 20 { self.queue.submit([]); self.wait()?; }
        }
        Ok(b)
    }
    pub fn empty(&self, label: &str, size: u64, usage: U) -> Result<wgpu::Buffer> {
        if size > self.limits.max_buffer_size || (usage.contains(U::STORAGE) && size > self.limits.max_storage_buffer_binding_size) {
            return Err(XenError::invalid(format!("the scene's '{label}' data is {:.2} GB; this GPU takes at most {:.2} GB in one buffer. Decimate the meshes or use the CPU renderer", size as f64 / 1e9, self.limits.max_storage_buffer_binding_size.min(self.limits.max_buffer_size) as f64 / 1e9)));
        }
        Ok(self.device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size, usage, mapped_at_creation: false }))
    }
    /// Gives back all memory kept for later.
    pub fn tidy(&self) -> Result<()> { self.spare.lock().unwrap_or_else(|e| e.into_inner()).clear(); self.shapes.lock().unwrap_or_else(|e| e.into_inner()).clear(); self.wait() }
    /// Storage buffers of at least these sizes, from what earlier jobs left where it fits. What they hold is left over: clear what must start empty.
    pub fn scratch(&self, sizes: &[(&str, u64)]) -> Result<Vec<wgpu::Buffer>> {
        let mut spare = std::mem::take(&mut *self.spare.lock().unwrap_or_else(|e| e.into_inner()));
        let got: Vec<Option<wgpu::Buffer>> = sizes.iter().map(|&(_, n)| { let i = spare.iter().enumerate().filter(|b| b.1.size() >= n && b.1.size() <= n * 2 + 4096).min_by_key(|b| b.1.size())?.0; Some(spare.swap_remove(i)) }).collect(); drop(spare);
        got.into_iter().zip(sizes).map(|(b, &(l, n))| b.map_or_else(|| self.empty(l, n.max(512).next_multiple_of(4), U::STORAGE | U::COPY_SRC | U::COPY_DST), Ok)).collect()
    }
    /// Keeps buffers of `scratch` for the next job, the small ones first, up to a tenth of the video memory: the desktop needs some too.
    pub fn keep(&self, mut v: Vec<wgpu::Buffer>) { v.sort_by_key(|b| b.size()); let mut left = self.memory().0 / 10; v.retain(|b| { let fits = b.size() <= left; if fits { left -= b.size(); } fits }); *self.spare.lock().unwrap_or_else(|e| e.into_inner()) = v; }
    /// The tree of a shape if it is known, else `make` begins one that the caller must build: then true.
    pub fn shape(&self, g: &Arc<xen_render::geom::Geom>, make: impl FnOnce() -> wgpu::Blas) -> (wgpu::Blas, bool) {
        let mut v = self.shapes.lock().unwrap_or_else(|e| e.into_inner()); if let Some(i) = v.iter().position(|x| Arc::ptr_eq(&x.0, g)) { let x = v.remove(i); let b = x.1.clone(); v.push(x); return (b, false); }
        let b = make(); const MOST: usize = 4_000_000; if g.tris.len() < MOST / 2 { v.push((g.clone(), b.clone())); while v.len() > 256 || v.iter().map(|x| x.0.tris.len()).sum::<usize>() > MOST { v.remove(0); } } (b, true)
    }
    pub fn wait(&self) -> Result<()> {
        self.device.poll(wgpu::PollType::wait_indefinitely()).map_err(|e| XenError::invalid(format!("waiting for the GPU failed: {e}")))?;
        self.check()
    }
    /// Waits for one submission.
    pub fn wait_for(&self, i: Option<wgpu::SubmissionIndex>) -> Result<()> {
        self.device.poll(wgpu::PollType::Wait { submission_index: i, timeout: None }).map_err(|e| XenError::invalid(format!("waiting for the GPU failed: {e}")))?;
        self.check()
    }
    /// Maps a MAP_READ buffer and hands its bytes to `f`.
    pub fn read<T>(&self, b: &wgpu::Buffer, f: impl FnOnce(&[u8]) -> T) -> Result<T> {
        let (tx, rx) = mpsc::channel();
        b.slice(..).map_async(wgpu::MapMode::Read, move |r| { let _ = tx.send(r); });
        self.wait()?;
        match rx.recv() { Ok(Ok(())) => {} e => return Err(XenError::invalid(format!("reading back from the GPU failed: {e:?}"))) }
        let v = b.slice(..).get_mapped_range().map_err(|e| XenError::invalid(format!("reading back from the GPU failed: {e}")))?;
        let r = f(&v);
        drop(v); b.unmap();
        Ok(r)
    }
    pub fn shader(&self, label: &str, src: &str) -> wgpu::ShaderModule { self.module(label, src, self.device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some(label), source: wgpu::ShaderSource::Wgsl(src.into()) })) }
    /// Without the checks wgpu injects into loops, indexing and ray queries: they slow the path tracer and its compilation a lot.
    pub fn shader_trusted(&self, label: &str, src: &str) -> wgpu::ShaderModule {
        let checks = wgpu::ShaderRuntimeChecks { bounds_checks: true, force_loop_bounding: false, ray_query_initialization_tracking: false, task_shader_dispatch_tracking: true, mesh_shader_primitive_indices_clamp: true, int_div_checks: true };
        // SAFETY: only this crate's own kernels come here: every loop in them has a counted bound, ray queries are initialised with finite rays before use and read in the documented order. Bounds checks stay on.
        let m = unsafe { self.device.create_shader_module_trusted(wgpu::ShaderModuleDescriptor { label: Some(label), source: wgpu::ShaderSource::Wgsl(src.into()) }, checks) };
        self.module(label, src, m)
    }
    fn module(&self, label: &str, src: &str, m: wgpu::ShaderModule) -> wgpu::ShaderModule {
        // wgpu's own error only says that there is one.
        for x in block(m.get_compilation_info()).messages { if x.message_type == wgpu::CompilationMessageType::Error {
            let at = x.location.map(|l| format!(" at line {}: {}", l.line_number, src.lines().nth(l.line_number.saturating_sub(1) as usize).unwrap_or("").trim())).unwrap_or_default();
            self.errors.lock().unwrap_or_else(|e| e.into_inner()).insert(0, format!("shader '{label}'{at}: {}", x.message));
        } }
        m
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn damaged_cache_files_are_refused() {
        let d = vec![1u8, 2, 3, 4, 5, 6, 7, 8, 9]; let mut s = seal(d.clone());
        assert_eq!(unseal(s.clone()), Some(d)); s[3] ^= 1; assert_eq!(unseal(s), None); assert_eq!(unseal(vec![1]), None);
    }
    #[test]
    fn wgpu_errors_become_results() {
        let c = match ctx() { Ok(c) => c, Err(e) => { assert!(e.to_string().contains("CPU renderer")); return; } };
        let e = c.job(|| { let _ = c.shader("bad", "fn f() { let x: i32 = 1.5; }"); Ok(()) }).unwrap_err();
        assert!(e.to_string().contains("GPU error"), "{e}");
        c.job(|| Ok(())).unwrap();
        let i = available().unwrap(); assert!(i.memory >= i.memory_free && !i.name.is_empty(), "{i:?}"); println!("{i:?}");
        assert!(c.need(1 << 50, "a test").unwrap_err().to_string().contains("GB free"));
    }
}
