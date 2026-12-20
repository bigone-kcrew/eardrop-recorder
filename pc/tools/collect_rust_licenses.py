"""Collect the license evidence for the Rust dependencies in cargo metadata."""
import json
import shutil
import sys
from pathlib import Path


def collect(metadata, destination):
    destination.mkdir(parents=True, exist_ok=True)
    report = []
    notices = Path(__file__).resolve().parents[1] / 'third_party'
    for package in metadata['packages']:
        source = Path(package['manifest_path']).parent
        target = destination / (package['name'] + '-' + package['version'])
        files = sorted(p for p in source.iterdir() if p.is_file() and
                       p.name.upper().startswith(('LICENSE', 'LICENCE', 'COPYING', 'NOTICE', 'UNLICENSE')))
        declared = package.get('license_file')
        if declared:
            extra = (source / declared).resolve()
            if extra.is_file() and extra not in files:
                files.append(extra)
        # These crates omit the upstream MIT license from their published tarballs.
        # Verified against each crate's .cargo_vcs_info.json revision in webview2-rs.
        supplement = {
            ('webview2-com', '0.38.2'): 'webview2-rs.LICENSE',
            ('webview2-com-sys', '0.38.2'): 'webview2-rs.LICENSE',
            ('webview2-com-macros', '0.8.1'): 'webview2-rs.LICENSE',
            ('native-windows-gui', '1.0.13'): 'native-windows-gui.LICENSE',
            ('newline-converter', '0.2.2'): 'newline-converter.LICENSE',
            ('yasna', '0.5.2'): 'yasna.LICENSE',
            ('whisper-rs-sys', '0.15.0'): 'whisper-rs.UNLICENSE',
        }
        name, version = package['name'], package['version']
        if extra := supplement.get((name, version)):
            files.append(notices / extra)
        if name.startswith('symphonia') and version == '0.5.5':
            files.append(notices / 'Symphonia-MPL-2.0.LICENSE')
        if name == 'whisper-rs-sys' and version == '0.15.0':
            files.append(source / 'whisper.cpp' / 'LICENSE')
        target.mkdir(parents=True, exist_ok=True)
        for f in files:
            shutil.copy2(f, target / f.name)
        report.append({'name': package['name'], 'version': package['version'],
                       'license': package.get('license'),
                       'files': [f.name for f in files]})
    (destination / 'manifest.json').write_text(json.dumps(report, indent=2), encoding='utf-8')


if __name__ == '__main__':
    collect(json.loads(Path(sys.argv[1]).read_text(encoding='utf-8-sig')), Path(sys.argv[2]))
