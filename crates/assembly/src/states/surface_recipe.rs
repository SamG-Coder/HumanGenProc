//! Experimental four-surface composition. The full captures retain their
//! original pins. These separate digests cover the reconstructed four-mesh
//! prefix only, before any procedural guide positions are computed.

use super::{
    Assembly, GroomInput, PRESET_IDS, Positions, SKIN, SURFACE_RECIPE_BYTES, decode_verified,
    recipe_percent, surface_replay, table,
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

pub(super) fn decode(
    body: &Assembly,
    key: &str,
    recipe: &mut [u8],
) -> Result<(&'static str, Positions), String> {
    let percent = recipe_percent(key)?;
    let (&key, entry) = table()
        .get_key_value(key)
        .filter(|(_, e)| e.meshes == PRESET_IDS && e.bytes == SURFACE_RECIPE_BYTES + 1_433_542 * 12)
        .ok_or("Unknown four-surface composition")?;
    if recipe.len() != SURFACE_RECIPE_BYTES
        || body.state_key().is_some()
        || body.quality_applied
        || PRESET_IDS.iter().any(|&id| {
            body.meshes
                .get(id)
                .is_none_or(|m| m.vertices.len() != m.original_vertices || !m.normals.is_empty())
        })
        || body.meshes.iter().position(|m| m.name == SKIN) != PRESET_IDS.last().copied()
        || body.hair.len() != 22
        || body.hair.iter().map(|g| g.anchors.len()).sum::<usize>() != 204_380
        || body.hair.iter().map(|g| g.positions.len()).sum::<usize>() != 1_433_542
    {
        return Err("Invalid four-surface composition layout".into());
    }
    surface_replay::transform(body, recipe, false, percent)?;
    if format!("{:x}", Sha256::digest(&*recipe)) != PINS[usize::from(percent - 13)] {
        return Err("Unrecognised composition surfaces".into());
    }
    let positions = decode_verified(body, entry, recipe, GroomInput::ProjectRest)?;
    Ok((key, positions))
}

#[cfg(test)]
mod tests;
