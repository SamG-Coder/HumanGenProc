"""Encode a mesh's changed render triangles as ascending LE records."""
import struct


def patch(index, changes):
    result = bytearray(struct.pack("<II", index, len(changes)))
    last = -1
    for row, i, j, k in changes:
        if row <= last:
            raise ValueError("Duplicate or out-of-order triangle")
        result.extend(struct.pack("<IIII", row, i, j, k))
        last = row
    return result
