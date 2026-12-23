"""Verify generated Rust ABI headers without modifying the source tree."""
from pathlib import Path
import subprocess
import sys

src = Path(__file__).resolve().parents[1] / 'src'
stale = []
for config in sorted((src / 'rust').glob('*/cbindgen.toml')):
    crate = config.parent.name
    stem = 'mep_json_rs' if crate == 'mep-json' else crate.replace('-', '_')
    header = src / 'include/rust' / (stem + '.h')
    generated = subprocess.check_output(
        [sys.argv[1] if len(sys.argv) > 1 else 'cbindgen', '--quiet', '--crate', crate, '--config', config.name],
        cwd=config.parent, encoding='utf-8',
    )
    if generated != header.read_text(encoding='utf-8'):
        stale.append(header.name)
if stale:
    sys.exit('Regenerate with cbindgen: ' + ', '.join(stale))
