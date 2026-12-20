"""Check the private Rust replay and publish only aggregated diagnostics."""
import csv
import hashlib
import json
import math
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
FRAMES = [1, 18, 35]


def check(ok, why):
    if not ok:
        raise ValueError(why)


def digest(path):
    h = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1048576), b""):
            h.update(block)
    return h.hexdigest()


def run(folder, executable):
    path = folder / 'index.json'
    data = json.loads(path.read_bytes())
    rows = data['meshes']
    check(len(rows) == len({m['name'] for m in rows}) == 615, 'Incomplete mesh set')
    check(data['frames'] == FRAMES, 'Unexpected frames')
    check(data['inputs'] == json.loads((HERE.parent / 'reference/baseline.json').read_bytes())['inputs'],
          'Unexpected source')
    for name in ['bind.bin'] + [f'{frame}.bin' for frame in FRAMES]:
        check(digest(folder / name) == data['files'][name], f'Corrupt {name}')
    layout = [len(data['bones']), len(rows)]
    for m in rows:
        layout.extend((m['vertices'], m['influences']))
    layout.extend(FRAMES)
    (folder / 'layout.txt').write_text(' '.join(map(str, layout)), encoding='ascii')
    response = subprocess.run([str(executable.resolve()), str(folder)], capture_output=True,
                              text=True, check=True)
    (folder / 'errors.csv').write_text('frame,mesh_id,max_mm,squared_sum_mm2,motion_mm\n' + response.stdout,
                                       encoding='ascii')
    results = list(csv.reader(response.stdout.splitlines()))
    check(len(results) == len(rows) * len(FRAMES), 'Incomplete replay')
    report = {
        'index_sha256': digest(path),
        'files': data['files'],
        'meshes': len(rows),
        'vertices': sum(m['vertices'] for m in rows),
        'influences': sum(m['influences'] for m in rows),
        'bones_used': len({b for m in rows for b in m['bones']}),
        'single_bone_meshes': sum(len(m['bones']) == 1 for m in rows),
        'node_prepasses': sum(bool(m['nodes']) for m in rows),
        'shape_keys': sum(m['shape_keys'] for m in rows),
        'poses': {},
    }
    for frame in FRAMES:
        group = [r for r in results if int(r[0]) == frame]
        check([int(r[1]) for r in group] == list(range(len(rows))), 'Missing or repeated pose result')
        check(all(math.isfinite(float(v)) and float(v) >= 0 for r in group for v in r[2:]),
              'Invalid residual')
        report['poses'][str(frame)] = {
            'max_mm': round(max(float(r[2]) for r in group), 9),
            'rms_mm': round(math.sqrt(math.fsum(float(r[3]) for r in group) / report['vertices']), 9),
            'moved_over_0.01mm': sum(float(r[4]) > 0.01 for r in group),
            'max_scale_deviation': data['scale_deviation'][str(frame)],
        }
    check_report(report)
    (folder / 'summary.json').write_text(json.dumps(report, indent=2, sort_keys=True) + '\n',
                                         encoding='utf8', newline='\n')
    return report


def check_report(report):
    check(report['meshes'] == 615 and report['vertices'] == 1067517, 'Inventory drift')
    check(report['influences'] == 5083686 and report['bones_used'] == 180, 'Binding drift')
    check(set(report['poses']) == set(map(str, FRAMES)), 'Missing pose')
    for metrics in report['poses'].values():
        check(metrics['moved_over_0.01mm'] == 615, 'Missing movement')
        check(metrics['max_scale_deviation'] < 1e-5, 'Nonrigid joint')
        check(0 <= metrics['rms_mm'] <= metrics['max_mm'] <= 0.001, 'Replay exceeds one micron')


if __name__ == '__main__':
    if len(sys.argv) not in (1, 3):
        sys.exit("Usage: python tools/muscles/verify.py [FOLDER EXECUTABLE]")
    result = run(*(Path(v) for v in sys.argv[1:])) if len(sys.argv) == 3 else None
    baseline = json.loads((HERE / 'baseline.json').read_bytes())
    check_report(baseline)
    if result:
        check(result == baseline, 'Investigate replay drift before changing the baseline')
        print('Verified all private muscle poses against Blender.')
    else:
        print('Checked the public summary only. No pose data loaded.')
