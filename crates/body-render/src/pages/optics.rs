//! Exact optical subset of T07 for drawing the exterior before the neural
//! layer is requested. T11 supplies the separate editable ocular lining.
use super::Page;
use crate::{BakeManifest, Renderer};
use sha2::{Digest, Sha256};
use wgpu::{self as gpu, util::DeviceExt};

// Original page order, vertex count, triangle count and material pass.
// Each draw contains 24-byte vertices followed by local u16 indices.
const DRAWS: [(usize, usize, bool); 5] = [
    (322, 640, true),
    (322, 640, true),
    (12, 8, false),
    (2702, 5328, false),
    (3468, 6496, false),
];

impl BakeManifest {
    /// Both detail levels have the same T07 hashes. Match the optical
    /// normals to this exact source revision before any GPU allocations.
    pub fn verify_eyes(&self, bytes: &[u8]) -> Result<(), String> {
        let source = (0..self.count())
            .find(|&i| self.chunk_mask(i) == 1 << 17)
            .and_then(|i| self.chunk_sha256(i))
            .ok_or("Missing neural layer")?;
        let expected = match source {
            // Fitted and calibrated models share their optical geometry.
            "4a2715c44ef1c1958b57cd4c37092160816608a09f3689ac6818bb77b514a278"
            | "961bede775b5833904c837e1d23181be9b6bb20ddbe2edec180c4c8c91b83ea2" => {
                "c8a33bd6aee734377a44b4b5860ccb4ddf66f139704764f214fa330dd7eb29b1"
            }
            "9ca4c4c72cfd22bd62d8d80d0b14a950cfaaa738b2c7383cd8e1eb90ed537b66" => {
                "11e12b84f3a0f61f9c8fba28289871692f7611ae88e6b932e1faddc4f7295918"
            }
            "b93b2195b6b803f53af249970cd0b1f9daed7c2c242237d4a79c3b84801fea20" => {
                "8c8a267764dbecd05f7973d4d206a4a216ff9cc002235698c0c475822963f927"
            }
            "758da03087c852dac94c80afeed9ec1a71ca4b5a37860457632cb9c5bd88fb6f" => {
                "f198869221abfc82fe4a2569994aa00d5675b428f7f1c22373842594e19907d3"
            }
            _ => return Err("Unknown optical source".into()),
        };
        if bytes.len() != Renderer::EYES_BYTES || format!("{:x}", Sha256::digest(bytes)) != expected
        {
            return Err("Optical geometry does not match this model".into());
        }
        Ok(())
    }
}

impl Renderer {
    /// Trusted decode bound for the shared full and viewport eye file.
    pub const EYES_BYTES: usize = 242_496;

    pub fn upload_eyes(&mut self, data: &[u8]) -> Result<(), String> {
        self.loading
            .as_ref()
            .ok_or("No static upload in progress")?
            .manifest
            .verify_eyes(data)?;
        let buffer = |usage, contents| {
            self.device
                .create_buffer_init(&gpu::util::BufferInitDescriptor {
                    label: Some("Exterior eyes"),
                    contents,
                    usage: super::page_usage(usage),
                })
        };
        let mut rest = data;
        let mut pages = Vec::with_capacity(DRAWS.len());
        for (vertices, triangles, transparent) in DRAWS {
            let (vertex, remaining) = rest.split_at(vertices * 24);
            let (index, remaining) = remaining.split_at(triangles * 6);
            rest = remaining;
            pages.push(Page {
                head_visible: true,
                head_indices: None,
                fibre: None,
                walk_roots: None,
                baked: None,
                vertex: buffer(gpu::BufferUsages::VERTEX, vertex),
                index: buffer(gpu::BufferUsages::INDEX, index),
                index_format: gpu::IndexFormat::Uint16,
                count: (triangles * 3) as u32,
                bit: 1 << 21,
                transparent,
            });
        }
        self.optics = pages;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn optical_draws_cover_one_exact_frame() {
        let mut bytes = 0;
        let mut corneas = 0;
        for (vertices, triangles, transparent) in DRAWS {
            assert!(vertices <= 65536 && triangles.is_multiple_of(2));
            corneas += usize::from(transparent);
            bytes += vertices * 24 + triangles * 6;
        }
        assert_eq!(corneas, 2);
        assert_eq!(bytes, Renderer::EYES_BYTES);
    }
}
