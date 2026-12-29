//! Основа Vulkan: подключение к драйверу, выбор видеокарты, очередь команд.

use std::{
    borrow::Cow,
    ffi::{CStr, c_void},
    mem::ManuallyDrop,
};

use anyhow::{Context as _, Result, ensure};
use ash::{ext, khr, vk};
use gpu_allocator::vulkan::{Allocator, AllocatorCreateDesc};
use raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use winit::window::Window;

const VALIDATION_LAYER: &CStr = c"VK_LAYER_KHRONOS_validation";

pub struct Context {
    /// Загруженная vulkan-1.dll. Должна жить дольше всего остального.
    _entry: ash::Entry,
    pub instance: ash::Instance,
    debug: Option<(ext::debug_utils::Instance, vk::DebugUtilsMessengerEXT)>,
    /// Surface: «холст» окна, понятный Vulkan.
    pub surface_loader: khr::surface::Instance,
    pub surface: vk::SurfaceKHR,
    pub physical_device: vk::PhysicalDevice,
    pub gpu_name: String,
    /// Логическое устройство: через него создаётся почти всё.
    pub device: ash::Device,
    /// Семейство очередей и сама очередь, куда отправляются команды.
    pub queue_family: u32,
    pub queue: vk::Queue,
    pub swapchain_loader: khr::swapchain::Device,
    /// ManuallyDrop: аллокатор надо уничтожить раньше устройства, вручную.
    pub allocator: ManuallyDrop<Allocator>,
}

impl Context {
    pub fn new(window: &Window) -> Result<Self> {
        // unsafe: ash даёт прямой доступ к Vulkan, а компилятор не может
        // проверить, что мы соблюдаем его правила. За нас это делают
        // validation layers во время работы (в debug-сборке).
        unsafe {
            let entry =
                ash::Entry::load().context("Vulkan не найден. Обновите драйвер видеокарты")?;
            let (instance, validation) = create_instance(&entry, window)?;
            let debug = if validation {
                Some(create_debug_messenger(&entry, &instance)?)
            } else {
                None
            };

            let surface_loader = khr::surface::Instance::new(&entry, &instance);
            let surface = ash_window::create_surface(
                &entry,
                &instance,
                window.display_handle()?.as_raw(),
                window.window_handle()?.as_raw(),
                None,
            )?;

            let (physical_device, queue_family, gpu_name) =
                choose_gpu(&instance, &surface_loader, surface)?;
            let device = create_device(&instance, physical_device, queue_family)?;
            let queue = device.get_device_queue(queue_family, 0);
            let swapchain_loader = khr::swapchain::Device::new(&instance, &device);

            let allocator = Allocator::new(&AllocatorCreateDesc {
                instance: instance.clone(),
                device: device.clone(),
                physical_device,
                debug_settings: Default::default(),
                buffer_device_address: false,
                allocation_sizes: Default::default(),
            })?;

            Ok(Self {
                _entry: entry,
                instance,
                debug,
                surface_loader,
                surface,
                physical_device,
                gpu_name,
                device,
                queue_family,
                queue,
                swapchain_loader,
                allocator: ManuallyDrop::new(allocator),
            })
        }
    }

    /// Ждёт, пока видеокарта закончит всю работу.
    pub fn wait_idle(&self) {
        if let Err(error) = unsafe { self.device.device_wait_idle() } {
            log::error!("device_wait_idle: {error}");
        }
    }
}

impl Drop for Context {
    fn drop(&mut self) {
        // Порядок обратный созданию.
        unsafe {
            ManuallyDrop::drop(&mut self.allocator);
            self.device.destroy_device(None);
            self.surface_loader.destroy_surface(self.surface, None);
            if let Some((loader, messenger)) = &self.debug {
                loader.destroy_debug_utils_messenger(*messenger, None);
            }
            self.instance.destroy_instance(None);
        }
    }
}

/// Возвращает instance и признак того, что validation layers включены.
unsafe fn create_instance(entry: &ash::Entry, window: &Window) -> Result<(ash::Instance, bool)> {
    unsafe {
        let version = entry
            .try_enumerate_instance_version()?
            .unwrap_or(vk::API_VERSION_1_0);
        ensure!(
            version >= vk::API_VERSION_1_3,
            "Нужен Vulkan 1.3, обновите драйвер видеокарты"
        );

        let mut validation = false;
        if cfg!(debug_assertions) {
            validation = entry
                .enumerate_instance_layer_properties()?
                .iter()
                .any(|layer| layer.layer_name_as_c_str() == Ok(VALIDATION_LAYER));
            if !validation {
                log::warn!("Validation layers не найдены: установите Vulkan SDK");
            }
        }

        let mut layers = Vec::new();
        let mut extensions =
            ash_window::enumerate_required_extensions(window.display_handle()?.as_raw())?.to_vec();
        if validation {
            layers.push(VALIDATION_LAYER.as_ptr());
            extensions.push(ext::debug_utils::NAME.as_ptr());
        }

        let app_info = vk::ApplicationInfo::default()
            .application_name(c"simrust")
            .api_version(vk::API_VERSION_1_3);
        let info = vk::InstanceCreateInfo::default()
            .application_info(&app_info)
            .enabled_layer_names(&layers)
            .enabled_extension_names(&extensions);
        Ok((entry.create_instance(&info, None)?, validation))
    }
}

/// Просит Vulkan присылать предупреждения и ошибки в нашу функцию.
unsafe fn create_debug_messenger(
    entry: &ash::Entry,
    instance: &ash::Instance,
) -> Result<(ext::debug_utils::Instance, vk::DebugUtilsMessengerEXT)> {
    use vk::{
        DebugUtilsMessageSeverityFlagsEXT as Severity, DebugUtilsMessageTypeFlagsEXT as Type,
    };

    let loader = ext::debug_utils::Instance::new(entry, instance);
    let info = vk::DebugUtilsMessengerCreateInfoEXT::default()
        .message_severity(Severity::WARNING | Severity::ERROR)
        .message_type(Type::GENERAL | Type::VALIDATION | Type::PERFORMANCE)
        .pfn_user_callback(Some(on_vulkan_message));
    let messenger = unsafe { loader.create_debug_utils_messenger(&info, None)? };
    log::info!("Validation layers включены");
    Ok((loader, messenger))
}

unsafe extern "system" fn on_vulkan_message(
    severity: vk::DebugUtilsMessageSeverityFlagsEXT,
    _: vk::DebugUtilsMessageTypeFlagsEXT,
    data: *const vk::DebugUtilsMessengerCallbackDataEXT<'_>,
    _: *mut c_void,
) -> vk::Bool32 {
    let message = unsafe { (*data).message_as_c_str() }
        .map_or(Cow::Borrowed("<без текста>"), CStr::to_string_lossy);
    if severity.contains(vk::DebugUtilsMessageSeverityFlagsEXT::ERROR) {
        log::error!("[vulkan] {message}");
    } else {
        log::warn!("[vulkan] {message}");
    }
    vk::FALSE // TRUE прервал бы вызов, это нужно только разработчикам слоёв
}

/// Выбирает подходящую видеокарту, дискретную в первую очередь.
unsafe fn choose_gpu(
    instance: &ash::Instance,
    surface_loader: &khr::surface::Instance,
    surface: vk::SurfaceKHR,
) -> Result<(vk::PhysicalDevice, u32, String)> {
    unsafe {
        let mut best: Option<(u32, vk::PhysicalDevice, u32, String)> = None;
        for gpu in instance.enumerate_physical_devices()? {
            let properties = instance.get_physical_device_properties(gpu);
            let name = properties
                .device_name_as_c_str()
                .unwrap_or(c"?")
                .to_string_lossy()
                .into_owned();
            let Some(queue_family) = check_gpu(instance, surface_loader, surface, gpu)? else {
                log::info!("Видеокарта {name} не подходит");
                continue;
            };
            let score = match properties.device_type {
                vk::PhysicalDeviceType::DISCRETE_GPU => 2,
                vk::PhysicalDeviceType::INTEGRATED_GPU => 1,
                _ => 0,
            };
            if best.as_ref().is_none_or(|(top, ..)| score > *top) {
                best = Some((score, gpu, queue_family, name));
            }
        }
        let (_, gpu, queue_family, name) =
            best.context("Не найдена видеокарта с поддержкой Vulkan 1.3")?;
        log::info!("Видеокарта: {name}");
        Ok((gpu, queue_family, name))
    }
}

/// Если видеокарта умеет всё нужное, возвращает номер семейства очередей,
/// которое может и рисовать, и выводить картинку в окно.
unsafe fn check_gpu(
    instance: &ash::Instance,
    surface_loader: &khr::surface::Instance,
    surface: vk::SurfaceKHR,
    gpu: vk::PhysicalDevice,
) -> Result<Option<u32>> {
    unsafe {
        if instance.get_physical_device_properties(gpu).api_version < vk::API_VERSION_1_3 {
            return Ok(None);
        }

        let mut features13 = vk::PhysicalDeviceVulkan13Features::default();
        let mut features = vk::PhysicalDeviceFeatures2::default().push_next(&mut features13);
        instance.get_physical_device_features2(gpu, &mut features);
        if features13.dynamic_rendering == vk::FALSE
            || features13.synchronization2 == vk::FALSE
            || features13.shader_demote_to_helper_invocation == vk::FALSE
        {
            return Ok(None);
        }

        let has_swapchain = instance
            .enumerate_device_extension_properties(gpu)?
            .iter()
            .any(|extension| extension.extension_name_as_c_str() == Ok(khr::swapchain::NAME));
        if !has_swapchain {
            return Ok(None);
        }

        let families = instance.get_physical_device_queue_family_properties(gpu);
        for (index, family) in (0u32..).zip(&families) {
            if family.queue_flags.contains(vk::QueueFlags::GRAPHICS)
                && surface_loader.get_physical_device_surface_support(gpu, index, surface)?
            {
                return Ok(Some(index));
            }
        }
        Ok(None)
    }
}

unsafe fn create_device(
    instance: &ash::Instance,
    gpu: vk::PhysicalDevice,
    queue_family: u32,
) -> Result<ash::Device> {
    let queues = [vk::DeviceQueueCreateInfo::default()
        .queue_family_index(queue_family)
        .queue_priorities(&[1.0])];
    let extensions = [khr::swapchain::NAME.as_ptr()];
    // Возможности нужно включать явно, даже если видеокарта их поддерживает.
    let mut features13 = vk::PhysicalDeviceVulkan13Features::default()
        .dynamic_rendering(true)
        .synchronization2(true)
        // Без неё в шейдере нельзя `discard`.
        .shader_demote_to_helper_invocation(true);
    let info = vk::DeviceCreateInfo::default()
        .queue_create_infos(&queues)
        .enabled_extension_names(&extensions)
        .push_next(&mut features13);
    Ok(unsafe { instance.create_device(gpu, &info, None)? })
}
