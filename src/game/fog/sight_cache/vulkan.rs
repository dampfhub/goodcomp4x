use std::io::Cursor;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use anyhow::{Context, Result, ensure};
use ash::{Entry, vk};

const BUFFER_BYTES: u64 = 4 * 1024 * 1024;

pub(in crate::game) struct VulkanSight {
    compute: Mutex<Compute>,
    calls: AtomicU64,
    nanos: AtomicU64,
}

impl VulkanSight {
    pub(in crate::game) fn new() -> Result<Self> {
        // SAFETY: the Vulkan loader remains alive in Compute until its instance is destroyed.
        let entry = unsafe { Entry::load()? };
        // SAFETY: the create info enables no extensions and points only to live local data.
        let instance = unsafe { entry.create_instance(&vk::InstanceCreateInfo::default(), None)? };
        let mut compute = Compute {
            _entry: entry,
            instance,
            device: None,
            queue: vk::Queue::null(),
            buffer: vk::Buffer::null(),
            memory: vk::DeviceMemory::null(),
            descriptor_layout: vk::DescriptorSetLayout::null(),
            descriptor_pool: vk::DescriptorPool::null(),
            set: vk::DescriptorSet::null(),
            layout: vk::PipelineLayout::null(),
            pipeline: vk::Pipeline::null(),
            command_pool: vk::CommandPool::null(),
            command: vk::CommandBuffer::null(),
            fence: vk::Fence::null(),
        };
        compute
            .initialize()
            .context("initializing Vulkan sight compute")?;
        Ok(Self {
            compute: Mutex::new(compute),
            calls: AtomicU64::new(0),
            nanos: AtomicU64::new(0),
        })
    }

    pub(super) fn compute(&self, input: &[u32], output: &mut [u32]) -> Result<()> {
        ensure!(
            std::mem::size_of_val(input) + std::mem::size_of_val(output) <= BUFFER_BYTES as usize,
            "World sight data exceeds the Vulkan experiment's buffer"
        );
        self.compute
            .lock()
            .expect("Vulkan worker panicked")
            .dispatch(input, output)
    }

    pub(super) fn record_call(&self, elapsed: Duration) {
        self.calls.fetch_add(1, Ordering::Relaxed);
        self.nanos
            .fetch_add(elapsed.as_nanos() as u64, Ordering::Relaxed);
    }

    pub(in crate::game) fn report(&self) {
        let calls = self.calls.load(Ordering::Relaxed);
        let ms = self.nanos.load(Ordering::Relaxed) as f64 / 1e6;
        eprintln!(
            "Vulkan sight: {calls} submissions, {ms:.2} ms summed worker wait, {:.2} ms/map",
            ms / calls.max(1) as f64
        );
    }
}

struct Compute {
    _entry: Entry,
    instance: ash::Instance,
    device: Option<ash::Device>,
    queue: vk::Queue,
    buffer: vk::Buffer,
    memory: vk::DeviceMemory,
    descriptor_layout: vk::DescriptorSetLayout,
    descriptor_pool: vk::DescriptorPool,
    set: vk::DescriptorSet,
    layout: vk::PipelineLayout,
    pipeline: vk::Pipeline,
    command_pool: vk::CommandPool,
    command: vk::CommandBuffer,
    fence: vk::Fence,
}

impl Compute {
    fn initialize(&mut self) -> Result<()> {
        // SAFETY: all handles are owned by this context. Create infos borrow live local arrays,
        // and every successfully created handle is stored for Drop before the next fallible call.
        unsafe {
            let mut candidates = Vec::new();
            for physical in self.instance.enumerate_physical_devices()? {
                let properties = self.instance.get_physical_device_properties(physical);
                if let Some(family) = self
                    .instance
                    .get_physical_device_queue_family_properties(physical)
                    .iter()
                    .position(|p| p.queue_flags.contains(vk::QueueFlags::COMPUTE))
                {
                    candidates.push((physical, family as u32, properties));
                }
            }
            let (physical, family, properties) = candidates
                .into_iter()
                .max_by_key(|(_, _, p)| match p.device_type {
                    vk::PhysicalDeviceType::DISCRETE_GPU => 3,
                    vk::PhysicalDeviceType::INTEGRATED_GPU => 2,
                    vk::PhysicalDeviceType::VIRTUAL_GPU => 1,
                    _ => 0,
                })
                .context("Vulkan found no compute queue")?;
            eprintln!(
                "Vulkan sight device: {}",
                properties.device_name_as_c_str()?.to_string_lossy()
            );
            let queues = [vk::DeviceQueueCreateInfo::default()
                .queue_family_index(family)
                .queue_priorities(&[1.0])];
            self.device = Some(self.instance.create_device(
                physical,
                &vk::DeviceCreateInfo::default().queue_create_infos(&queues),
                None,
            )?);
            let device = self.device.as_ref().unwrap();
            self.queue = device.get_device_queue(family, 0);
            self.buffer = device.create_buffer(
                &vk::BufferCreateInfo::default()
                    .size(BUFFER_BYTES)
                    .usage(vk::BufferUsageFlags::STORAGE_BUFFER),
                None,
            )?;
            let requirements = device.get_buffer_memory_requirements(self.buffer);
            let memory = self
                .instance
                .get_physical_device_memory_properties(physical);
            let required =
                vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT;
            let memory_index = (0..memory.memory_type_count)
                .filter(|&i| requirements.memory_type_bits & (1 << i) != 0)
                .filter(|&i| {
                    memory.memory_types[i as usize]
                        .property_flags
                        .contains(required)
                })
                .max_by_key(|&i| {
                    memory.memory_types[i as usize]
                        .property_flags
                        .contains(vk::MemoryPropertyFlags::HOST_CACHED)
                })
                .context("Vulkan found no coherent host-visible storage memory")?;
            self.memory = device.allocate_memory(
                &vk::MemoryAllocateInfo::default()
                    .allocation_size(requirements.size)
                    .memory_type_index(memory_index),
                None,
            )?;
            device.bind_buffer_memory(self.buffer, self.memory, 0)?;
            let bindings = [vk::DescriptorSetLayoutBinding::default()
                .binding(0)
                .descriptor_count(1)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .stage_flags(vk::ShaderStageFlags::COMPUTE)];
            self.descriptor_layout = device.create_descriptor_set_layout(
                &vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings),
                None,
            )?;
            let layouts = [self.descriptor_layout];
            self.layout = device.create_pipeline_layout(
                &vk::PipelineLayoutCreateInfo::default().set_layouts(&layouts),
                None,
            )?;
            let sizes = [vk::DescriptorPoolSize {
                ty: vk::DescriptorType::STORAGE_BUFFER,
                descriptor_count: 1,
            }];
            self.descriptor_pool = device.create_descriptor_pool(
                &vk::DescriptorPoolCreateInfo::default()
                    .max_sets(1)
                    .pool_sizes(&sizes),
                None,
            )?;
            self.set = device.allocate_descriptor_sets(
                &vk::DescriptorSetAllocateInfo::default()
                    .descriptor_pool(self.descriptor_pool)
                    .set_layouts(&layouts),
            )?[0];
            let buffers = [vk::DescriptorBufferInfo::default()
                .buffer(self.buffer)
                .range(BUFFER_BYTES)];
            device.update_descriptor_sets(
                &[vk::WriteDescriptorSet::default()
                    .dst_set(self.set)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&buffers)],
                &[],
            );
            let code = ash::util::read_spv(&mut Cursor::new(include_bytes!(concat!(
                env!("OUT_DIR"),
                "/world_sight.comp.spv"
            ))))?;
            let shader = device
                .create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&code), None)?;
            let stage = vk::PipelineShaderStageCreateInfo::default()
                .stage(vk::ShaderStageFlags::COMPUTE)
                .module(shader)
                .name(c"main");
            let pipelines = device.create_compute_pipelines(
                vk::PipelineCache::null(),
                &[vk::ComputePipelineCreateInfo::default()
                    .stage(stage)
                    .layout(self.layout)],
                None,
            );
            device.destroy_shader_module(shader, None);
            self.pipeline = match pipelines {
                Ok(pipelines) => pipelines[0],
                Err((partial, err)) => {
                    for pipeline in partial {
                        device.destroy_pipeline(pipeline, None);
                    }
                    return Err(err.into());
                }
            };
            self.command_pool = device.create_command_pool(
                &vk::CommandPoolCreateInfo::default().queue_family_index(family),
                None,
            )?;
            self.command = device.allocate_command_buffers(
                &vk::CommandBufferAllocateInfo::default()
                    .command_pool(self.command_pool)
                    .command_buffer_count(1),
            )?[0];
            self.fence = device.create_fence(&vk::FenceCreateInfo::default(), None)?;
        }
        Ok(())
    }

    fn dispatch(&mut self, input: &[u32], output: &mut [u32]) -> Result<()> {
        let device = self.device.as_ref().unwrap();
        // SAFETY: the mutex grants exclusive access to the allocation, commands and queue.
        // Input/output are disjoint parts of the bounds-checked buffer. Submission exposes
        // coherent host writes. The barrier and fence make shader writes visible before copying.
        unsafe {
            let ptr = device
                .map_memory(self.memory, 0, BUFFER_BYTES, vk::MemoryMapFlags::empty())?
                .cast::<u32>();
            let result = (|| -> Result<()> {
                ptr.copy_from_nonoverlapping(input.as_ptr(), input.len());
                device.reset_command_pool(self.command_pool, vk::CommandPoolResetFlags::empty())?;
                device.begin_command_buffer(
                    self.command,
                    &vk::CommandBufferBeginInfo::default()
                        .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
                )?;
                device.cmd_bind_pipeline(
                    self.command,
                    vk::PipelineBindPoint::COMPUTE,
                    self.pipeline,
                );
                device.cmd_bind_descriptor_sets(
                    self.command,
                    vk::PipelineBindPoint::COMPUTE,
                    self.layout,
                    0,
                    &[self.set],
                    &[],
                );
                device.cmd_dispatch(self.command, (output.len() as u32).div_ceil(64), 1, 1);
                let barrier = vk::MemoryBarrier::default()
                    .src_access_mask(vk::AccessFlags::SHADER_WRITE)
                    .dst_access_mask(vk::AccessFlags::HOST_READ);
                device.cmd_pipeline_barrier(
                    self.command,
                    vk::PipelineStageFlags::COMPUTE_SHADER,
                    vk::PipelineStageFlags::HOST,
                    vk::DependencyFlags::empty(),
                    &[barrier],
                    &[],
                    &[],
                );
                device.end_command_buffer(self.command)?;
                device.reset_fences(&[self.fence])?;
                device.queue_submit(
                    self.queue,
                    &[vk::SubmitInfo::default().command_buffers(&[self.command])],
                    self.fence,
                )?;
                device.wait_for_fences(&[self.fence], true, u64::MAX)?;
                output
                    .as_mut_ptr()
                    .copy_from_nonoverlapping(ptr.add(input.len()), output.len());
                Ok(())
            })();
            if result.is_err() {
                let _ = device.device_wait_idle();
            }
            device.unmap_memory(self.memory);
            result
        }
    }
}

impl Drop for Compute {
    fn drop(&mut self) {
        // SAFETY: no callers remain. Each handle is either null or owned by this context.
        unsafe {
            if let Some(device) = &self.device {
                let _ = device.device_wait_idle();
                device.destroy_fence(self.fence, None);
                device.destroy_command_pool(self.command_pool, None);
                device.destroy_pipeline(self.pipeline, None);
                device.destroy_pipeline_layout(self.layout, None);
                device.destroy_descriptor_pool(self.descriptor_pool, None);
                device.destroy_descriptor_set_layout(self.descriptor_layout, None);
                device.destroy_buffer(self.buffer, None);
                device.free_memory(self.memory, None);
                device.destroy_device(None);
            }
            self.instance.destroy_instance(None);
        }
    }
}
