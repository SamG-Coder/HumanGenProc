//! Shared input boundary. The full assembly and isolated crop use independent pins.
use human_model::Patch;
use sha2::{Digest, Sha256};

#[cfg(any(target_arch = "wasm32", test))]
mod agent;
#[cfg(any(target_arch = "wasm32", feature = "native-exterior"))]
mod body;
#[cfg(any(target_arch = "wasm32", test))]
mod camera;
#[cfg(any(target_arch = "wasm32", test, feature = "native-exterior"))]
mod design;
#[cfg(any(target_arch = "wasm32", test, feature = "native-exterior"))]
mod english;
#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "studio/export.rs"]
mod export;
#[cfg(all(feature = "native-exterior", not(target_arch = "wasm32")))]
pub mod exterior;
#[cfg(any(target_arch = "wasm32", test))]
mod head_compare;
#[cfg(any(target_arch = "wasm32", test, feature = "native-exterior"))]
mod identity;
#[cfg(any(target_arch = "wasm32", test))]
mod rig_export;
#[cfg(target_arch = "wasm32")]
mod studio;
#[cfg(any(target_arch = "wasm32", test))]
mod transport;
#[cfg(target_arch = "wasm32")]
mod web;

/// Installers check the capability before serving a build without captured guides.
#[cfg(all(target_arch = "wasm32", feature = "generated"))]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn generated_studio() -> bool {
    true
}

/// Indicates this installer needs split surface and adipose files.
#[cfg(all(target_arch = "wasm32", feature = "exterior"))]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn exterior_studio() -> bool {
    true
}

pub const CHIN_DIGEST: &str = "841e56e589974c88563634cba50a5cbd3449f94d246fc76b44d28e27625ce9c6";

pub fn load_patch(raw: &str) -> Result<Patch, String> {
    let patch = if raw.is_empty() {
        Patch::synthetic()
    } else {
        if raw.len() > 4_000_000 || format!("{:x}", Sha256::digest(raw.as_bytes())) != CHIN_DIGEST {
            return Err("Unrecognised chin reference. Check the Blender extraction digest.".into());
        }
        serde_json::from_str(raw).map_err(|err| err.to_string())?
    };
    patch.validate()?;
    Ok(patch)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_replaced_reference_even_if_valid_geometry() {
        let raw = serde_json::to_string(&load_patch("").unwrap()).unwrap();
        assert!(load_patch(&raw).is_err());
    }
}
