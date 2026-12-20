# M1 guide parity

Run `python -m unittest discover -s tests/parity` for the synthetic checks.
For a real comparison, run `python tests/parity/check.py .local` after the Blender
export, the independent oracle and separate native and browser captures.

The directory must contain chin.json, oracle.json, native.json and web.json.
Each host capture has four full guide snapshots named before, preview, applied
and undone. The uploads array holds four cumulative byte counters in the same
order, each a triple of skin, hair and camera bytes. Keep captures local.

The check compares every point on the original and clipped polylines. The
1 micrometre tolerance allows for float32 coordinates at 1.54 metres above
the origin. It tests the numerical port only. The Blender root already has
a small residual relative to its barycentric attachment. Root errors measure
that residual in the host, including the cross-host rows. The other cross-host
errors measure differences between hosts. Apply and undo require identical
decoded geometry within each host. Reject changed skin, changed short
guides, missing hair uploads and unrelated skin uploads.

These checks cannot establish which executable produced a JSON capture.
Run both hosts afresh for each comparison. Renderer counters are
self-reported. Screen quality and actual driver transfers need separate review.
