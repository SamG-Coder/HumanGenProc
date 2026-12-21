//! Independently authenticated compositions. The original four-surface
//! digest still covers every revealed T02, including deferred loads.

use super::{
    Assembly, CommittedSurfaces, EXTERIOR_RECIPE_BYTES, GroomInput, PRESET_IDS, Positions, SKIN,
    SURFACE_RECIPE_BYTES, composition, decode_verified, recipe_percent, surface_replay,
};
use sha2::{Digest, Sha256};

// SHA-256 over the first 407,459 XYZ triples in each verified capture,
// ascending from fat/13 to fat/32. The 12% state uses the rest template.
const PINS: [&str; 20] = [
    "00c43528bc73b3c14ae5b3ff5d99103a0c98a670d6902f95349e05d12b03d57b",
    "f26a196e356f04bdab4ce4788c8cba4cee724d151c8f952589595f829cb17558",
    "6c856d346185cd72c98bd9ebe80d4e0027b5c78a08d4cbd62ea8ef8bc471df8f",
    "90052ee2776b85147a4c31cc148aa775de525edb5c80497df81f4b17ea240f56",
    "b547d1196c1515c3af17112717a1e795097fdaf916dec7909661a755bb0780e7",
    "825314ce8edf8a8f2727bfdb7e9ca1d49f23d232c8e01569687964623fd3ed63",
    "da092dac4da19dca18ec0d10856fbcc7c8bd74faf2326e1f2bdf4c0c95d30c33",
    "72a1a536c06c5860302e83453a17b049517740d270ef39ae887b1ca315274d4f",
    "2295c8e7f65c101cd1ffcdfd5bfed97b7a770184721d239bf037cf14e54dd6c0",
    "1f54a8f0d4d0a8580a299aa6ae030682487995e140676a5b635f8069dea2ed87",
    "87721b6d9610c0ace08e04038c501aff6a70092825808fe70ecd23945c7b8524",
    "ed75281920b31e9acc1ed967ab15117f17a92d91ac95fd1ed078555b2dacbced",
    "153941c6bf5f11f5840c8f78871dc2ba0bf50d8cfd6eb584a3f80a1ccb89f714",
    "94eafa28825e403640f5cb213d999b998d21b23c8d9386b1f9a813eaa85d9613",
    "eeb427c4bd51033404a1b3e827e686e4cc6b9f860dfb2f40a4d238ee848bf9aa",
    "60a4a693cecd8faaf44005708ba8d5aa50f76563aae1e4ce732ca99582da3cab",
    "d5cd1720774637f29696627ca1d6fa713f6f2441afb5121188c3336521c7fe6b",
    "3f652da772e31ccd3ed915ccf2bf76ed924b187d6a5a8ccdee2b0f9e9395b48d",
    "0a46beaace76951639711f13c287f51795527f1508243271901a4406a605c1ff",
    "3a2bc5b96a7c72dee9be9dc58e1174c2b49756ff929f3bdacadc087dbe50e53a",
];

// The T11/T09 suffix of each checked four-surface prefix, in the same
// composition order. No guide or shell data enters these digests.
const EXTERIOR_PINS: [&str; 20] = [
    "1e7fc0c8e619f20bc56f7aba0ad2b27e5a490fa4280e7b590e6a2cac712be6d1",
    "0eedbba00b63c7f6906d736c78bb2ef4989b4796415e2a891dfba533a5ab058c",
    "22fa062c306c9a21c2217feebf8d79bf99ecb44e556e05fbb9ba8ce53bc0d8ed",
    "6d2f6e4a1ed4043ea4d3b62d7021b9634126643bede4c74fb2ae919d5f901c73",
    "732d09c0001fc8e74993f6b4a7f35fa132ee3c886ee3f8d95685f8cdcab57045",
    "37a1fccef20b2d78fec976b4334894b7434159926e244e50881c5b023b4bcb1e",
    "b6cf9a5255aabfbb7f4baae25fe0fba30fa0261e8c6af6bbf60e87fe6dcf67c7",
    "67d8f971c6beec1f7dbb13ab689b5ffebda8ff51444e14fc8ff41701394f2276",
    "ae7eb80220bedeedd110624e02af03e8cb7d49e6ec30794804e06d63391127ea",
    "b366cba0b51724d3762bedee621c4caa75a4c3127cc84471d06ea1a36dd30bfd",
    "a2c7baeeda8032010f6cea811348ac7d13542ae85b4443d5fa9ff12e969b6a00",
    "0330af4f989e7d57c14f78eb19ad25824ee30b45873a03ddf1c61f8ede6742b9",
    "f953c3a76b99e4d952ed1b5242928d5c2036c29e17e8d2484341882f65f7ad51",
    "1c34806735ba5b02ab39d7786d00afaec603e6d5a619b0ab8d18a3ea3d4316e2",
    "6bde945528fc4d760ba9bbf13294c77416d129cd8ce81b3cedd08e208bd1ea68",
    "d744b9ba9b834218a121c66740fd04fb134a24f10d0efcdd9c7030943324fb10",
    "dcd5c9e9632fd4f1287c70c7e2e7771b6208e58dc5a420037053ea143517e447",
    "0afb5347b531e73d7f907c86cf5daa8f8c11a6517418e56fd38697c3a44c5c51",
    "02a0de48e3818fa0c67fb45a504d6223c7915c1f1908c0886ed4fee69fcb16e7",
    "1ea9e73c6315d6c592fa168fff06cee2ce36dda3509d8aef451589e403fd14ac",
];

/// Native installer check. Rebuild the original HGPRCP02 positions in place
/// against the guide-free rest body and check both pre-existing and split pins.
#[cfg(not(target_arch = "wasm32"))]
pub fn verify_surface_recipe(body: &Assembly, key: &str, recipe: &mut [u8]) -> Result<(), String> {
    let percent = recipe_percent(key)?;
    if composition(key).is_none() || body.quality_applied {
        return Err("Invalid composition source".into());
    }
    surface_replay::transform(body, recipe, false, percent)?;
    let (exterior, _) = super::split_surface_recipe(recipe)?;
    let index = usize::from(percent - 13);
    if format!("{:x}", Sha256::digest(&*recipe)) != PINS[index]
        || format!("{:x}", Sha256::digest(exterior)) != EXTERIOR_PINS[index]
    {
        return Err("Unrecognised composition surfaces".into());
    }
    Ok(())
}

pub(super) fn decode(
    body: &Assembly,
    key: &str,
    recipe: &mut [u8],
    exterior: bool,
) -> Result<(&'static str, Positions), String> {
    let percent = recipe_percent(key)?;
    let (key, mut entry) = composition(key).ok_or("Unknown surface composition")?;
    let index = usize::from(percent - 13);
    let (size, pin) = if exterior {
        entry.meshes.remove(0);
        (EXTERIOR_RECIPE_BYTES, EXTERIOR_PINS[index])
    } else {
        (SURFACE_RECIPE_BYTES, PINS[index])
    };
    if recipe.len() != size
        || body.state_key().is_some()
        || body.quality_applied
        || entry.meshes.iter().any(|&id| {
            body.meshes
                .get(id)
                .is_none_or(|m| m.vertices.len() != m.original_vertices || !m.normals.is_empty())
        })
        || body.meshes.iter().position(|m| m.name == SKIN) != PRESET_IDS.last().copied()
        || body.hair.len() != 22
        || body.hair.iter().map(|g| g.anchors.len()).sum::<usize>() != 204_380
        || body.hair.iter().map(|g| g.positions.len()).sum::<usize>() != 1_433_542
    {
        return Err("Invalid surface composition layout".into());
    }
    if exterior {
        surface_replay::exterior(body, recipe)?;
    } else {
        surface_replay::transform(body, recipe, false, percent)?;
    }
    if format!("{:x}", Sha256::digest(&*recipe)) != pin {
        return Err("Unrecognised composition surfaces".into());
    }
    let mut positions = decode_verified(body, &entry, recipe, GroomInput::ProjectRest)?;
    if exterior {
        // Moving an empty vector through install/release keeps the rest
        // shell safe even when it was uploaded for an earlier composition.
        positions.meshes.insert(0, Vec::new());
    }
    Ok((key, positions))
}

pub(super) fn restore_adipose(
    body: &Assembly,
    current: &mut CommittedSurfaces,
    recipe: &mut [u8],
) -> Result<(), String> {
    let percent = recipe_percent(current.key)?;
    if !current.vertices[0].is_empty() {
        return Err("Adipose positions already loaded".into());
    }
    surface_replay::adipose(body, recipe, &current.vertices[3], percent)?;
    // Hash in capture order without copying the already committed exterior.
    let mut digest = Sha256::new();
    digest.update(&*recipe);
    for points in &current.vertices[1..] {
        #[cfg(target_endian = "little")]
        digest.update(bytemuck::cast_slice::<_, u8>(points));
        #[cfg(target_endian = "big")]
        for point in points.iter().flatten() {
            digest.update(point.to_le_bytes());
        }
    }
    if format!("{:x}", digest.finalize()) != PINS[usize::from(percent - 13)] {
        return Err("Adipose positions do not match the current exterior".into());
    }
    current.vertices[0] = recipe
        .as_chunks::<12>()
        .0
        .iter()
        .map(|&row| crate::triplet(row).map(f32::from_bits))
        .collect();
    Ok(())
}

#[cfg(test)]
mod tests;
