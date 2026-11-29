//! User-extensible WGSL fragment shaders, custom shader pipelines, and effect filters.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, OnceLock, RwLock};

/// Unique identifier for a registered custom WGSL shader.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct ShaderId(pub u32);

impl ShaderId {
    pub const fn from_raw(raw: u32) -> Self {
        Self(raw)
    }

    pub const fn raw(self) -> u32 {
        self.0
    }
}

/// Description of a user-extensible WGSL fragment shader.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomShaderDescriptor {
    pub label: String,
    pub wgsl: String,
    pub entry_point: String,
}

impl CustomShaderDescriptor {
    pub fn new(label: impl Into<String>, wgsl: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            wgsl: wgsl.into(),
            entry_point: "fs_main".to_string(),
        }
    }

    pub fn with_entry_point(mut self, entry_point: impl Into<String>) -> Self {
        self.entry_point = entry_point.into();
        self
    }
}

/// Thread-safe registry for registering and looking up custom WGSL fragment shaders.
#[derive(Debug, Clone, Default)]
pub struct ShaderRegistry {
    shaders: Arc<RwLock<HashMap<ShaderId, CustomShaderDescriptor>>>,
    next_id: Arc<AtomicU32>,
}

impl ShaderRegistry {
    /// Return the process-wide global shader registry consulted by GPU render pipelines by default.
    pub fn global() -> &'static Self {
        static GLOBAL: OnceLock<ShaderRegistry> = OnceLock::new();
        GLOBAL.get_or_init(Self::new)
    }

    pub fn new() -> Self {
        Self {
            shaders: Arc::new(RwLock::new(HashMap::new())),
            next_id: Arc::new(AtomicU32::new(1)),
        }
    }

    /// Register a custom WGSL shader and return its generated [`ShaderId`].
    pub fn register(&self, descriptor: CustomShaderDescriptor) -> ShaderId {
        let mut map = self.shaders.write().expect("ShaderRegistry lock poisoned");
        loop {
            let id = ShaderId(self.next_id.fetch_add(1, Ordering::Relaxed));
            if let std::collections::hash_map::Entry::Vacant(e) = map.entry(id) {
                e.insert(descriptor);
                return id;
            }
        }
    }

    /// Register a custom WGSL shader under an explicit [`ShaderId`].
    pub fn register_with_id(&self, id: ShaderId, descriptor: CustomShaderDescriptor) {
        if let Ok(mut map) = self.shaders.write() {
            map.insert(id, descriptor);
        }
    }

    /// Retrieve a cloned descriptor for `id` if registered.
    pub fn get(&self, id: ShaderId) -> Option<CustomShaderDescriptor> {
        self.shaders.read().ok()?.get(&id).cloned()
    }

    /// Unregister a shader by `id`.
    pub fn unregister(&self, id: ShaderId) -> Option<CustomShaderDescriptor> {
        self.shaders.write().ok()?.remove(&id)
    }

    /// Count of currently registered shaders.
    pub fn len(&self) -> usize {
        self.shaders.read().map(|m| m.len()).unwrap_or(0)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shader_registry_registers_and_retrieves() {
        let reg = ShaderRegistry::new();
        assert!(reg.is_empty());

        let id = reg.register(CustomShaderDescriptor::new(
            "ripple",
            "@fragment fn fs_main() -> @location(0) vec4<f32> { return vec4<f32>(1.0); }",
        ));
        assert_eq!(reg.len(), 1);
        let desc = reg.get(id).expect("must find registered shader");
        assert_eq!(desc.label, "ripple");
        assert_eq!(desc.entry_point, "fs_main");

        let id2 = ShaderId::from_raw(99);
        reg.register_with_id(
            id2,
            CustomShaderDescriptor::new("vignette", "// wgsl").with_entry_point("fs_vignette"),
        );
        assert_eq!(reg.len(), 2);
        assert_eq!(reg.get(id2).unwrap().entry_point, "fs_vignette");

        assert!(reg.unregister(id).is_some());
        assert_eq!(reg.len(), 1);
    }

    #[test]
    fn shader_registry_register_skips_explicitly_registered_ids() {
        let reg = ShaderRegistry::new();
        reg.register_with_id(
            ShaderId(1),
            CustomShaderDescriptor::new("explicit_1", "// code 1"),
        );
        let auto_id = reg.register(CustomShaderDescriptor::new("auto_2", "// code 2"));
        assert_eq!(auto_id, ShaderId(2));
        assert_eq!(reg.get(ShaderId(1)).unwrap().label, "explicit_1");
        assert_eq!(reg.get(ShaderId(2)).unwrap().label, "auto_2");
    }
}
