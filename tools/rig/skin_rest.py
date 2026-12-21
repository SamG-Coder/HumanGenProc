"""Extract just the static Mandible weights for the evaluated T09 skin.

    blender.exe tools/rig/skin_rest.py Groom.blend .local/rig-rest/mandible.bin

The public skin package can be built without opening any motion stream.
No keyframes, drivers or poses are sampled. The output must match the pinned
rest weights and the ordering of the 134,709 evaluated skin vertices.
"""
from hashlib import sha256
import json
from pathlib import Path
import sys

import bpy

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from rest_export import ROOT, digest, load, require


def extract(groom):
    pin = json.loads((HERE.parent / "reference/baseline.json").read_bytes())["inputs"]["Groom.blend"]
    scene, rig = load(groom, pin)
    require(rig.data.pose_position == "REST", "Require the frozen rest assembly")
    graph = bpy.context.evaluated_depsgraph_get()
    skin = scene.objects["Skin   |   Outer surface"].evaluated_get(graph)
    require(len(skin.data.vertices) == 134709, "Unexpected evaluated skin")
    group = skin.vertex_groups["Mandible"].index
    weights = bytearray(len(skin.data.vertices))
    for point in skin.data.vertices:
        for link in point.groups:
            if link.group == group:
                weights[point.index] = round(link.weight * 255)
                break
    require(sha256(weights).hexdigest() ==
            "9eefb786df43010928a50fd322414060ca0a34ffbd39c66fbfea55f2d7bb5be9",
            "Rest weight membership or vertex order changed")
    require(digest(groom) == pin, "Input changed during extraction")
    return weights


if __name__ == "__main__":
    source, target = (Path(value).resolve() for value in sys.argv[1:])
    require(target.is_relative_to((ROOT / ".local").resolve()), "Choose a private output")
    result = extract(source)
    with target.open("xb") as stream:
        stream.write(result)
    print("Static T09 mandible weights verified", len(result))
