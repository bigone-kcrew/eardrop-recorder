"""Collect the license evidence for the Rust dependencies in cargo metadata."""
import json
import shutil
import sys
from pathlib import Path


def collect(metadata, destination):
    destination.mkdir(parents=True, exist_ok=True)
    report = []
    for package in metadata['packages']:
        source = Path(package['manifest_path']).parent
        target = destination / (package['name'] + '-' + package['version'])
        files = sorted(p for p in source.iterdir() if p.is_file() and
                       p.name.upper().startswith(('LICENSE', 'LICENCE', 'COPYING', 'NOTICE')))
        declared = package.get('license_file')
        if declared:
            extra = (source / declared).resolve()
            if extra.is_file() and extra not in files:
                files.append(extra)
        # These crates omit the upstream MIT license from their published tarballs.
        # Verified against each crate's .cargo_vcs_info.json revision in webview2-rs.
        supplement = {
            ('webview2-com', '0.38.2'), ('webview2-com-sys', '0.38.2'),
            ('webview2-com-macros', '0.8.1'),
        }
        if (package['name'], package['version']) in supplement:
            files.append(Path(__file__).resolve().parents[1] / 'third_party' / 'webview2-rs.LICENSE')
        target.mkdir(parents=True, exist_ok=True)
        for f in files:
            shutil.copy2(f, target / f.name)
        report.append({'name': package['name'], 'version': package['version'],
                       'license': package.get('license'),
                       'files': [f.name for f in files]})
    (destination / 'manifest.json').write_text(json.dumps(report, indent=2), encoding='utf-8')


if __name__ == '__main__':
    collect(json.loads(Path(sys.argv[1]).read_text(encoding='utf-8-sig')), Path(sys.argv[2]))
