"""Check source material sockets and limbal opacity for the pinned eye meshes."""
from pathlib import Path
import hashlib
import json
import sys
import bpy
import numpy as np


def main(source):
    pin = json.loads((Path(__file__).resolve().parents[1] / "reference/baseline.json").read_bytes())
    with source.open("rb") as f:
        if hashlib.file_digest(f, "sha256").hexdigest() != pin["inputs"]["Groom.blend"]:
            raise ValueError("Unrecognised original")
    bpy.ops.wm.open_mainfile(filepath=str(source), use_scripts=False)
    scene = bpy.context.scene
    scene.frame_set(240)
    dg = bpy.context.evaluated_depsgraph_get()
    for side in "lr":
        for part in ["Iris", "Sclera", "Retina", "Lens", "Cornea",
                     "Marginal conjunctiva estimate", "Bulbar conjunctiva estimate"]:
            obj = scene.objects[f"{part}.{side}"].evaluated_get(dg)
            mat = obj.data.materials[0]
            print(obj.name, mat.name)
            for n in mat.node_tree.nodes:
                if n.type in ("BSDF_GLASS", "BSDF_ANISOTROPIC", "BSDF_PRINCIPLED"):
                    print(n.type, n.inputs[0].default_value[:], n.inputs["Roughness"].default_value)
                if n.type == "FRESNEL":
                    print("Fresnel", n.inputs[0].default_value)
            if part.startswith("Bulbar"):
                vals = np.array([a.value for a in obj.data.attributes["Limbal transition"].data])
                alpha = 1 - vals.reshape(49, 256)
                medians = np.median(alpha, axis=1)
                print("Limbal opacity", medians[:24].tolist())
                print("Maximum deviation from row median", np.max(abs(alpha - medians[:, None])))
            if part.startswith("Marginal"):
                vals = np.array([a.value for a in obj.data.attributes["depth"].data])
                print("Mucosal depths", np.unique(vals).tolist())


if __name__ == "__main__":
    main(Path(sys.argv[1]).resolve())
