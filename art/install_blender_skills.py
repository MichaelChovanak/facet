"""Install the requested upstream pack locally, including sibling references."""
import io
import json
import pathlib
import subprocess
import sys
import urllib.request
import zipfile

ROOT = pathlib.Path(__file__).resolve().parent
DEST = ROOT / '.agents' / 'skills'
REPO = 'arjun988/blender-skills'

def fetch(url):
    req = urllib.request.Request(url, headers={'User-Agent': 'Facet-skill-setup'})
    with urllib.request.urlopen(req, timeout=60) as response:
        return response.read()

def main():
    commit = json.loads(fetch(f'https://api.github.com/repos/{REPO}/commits/main'))['sha']
    archive = zipfile.ZipFile(io.BytesIO(fetch(f'https://codeload.github.com/{REPO}/zip/{commit}')))
    prefix = f'blender-skills-{commit}/.claude/skills/'
    paths = sorted({'.claude/skills/' + name[len(prefix):].split('/')[0]
                    for name in archive.namelist()
                    if name.startswith(prefix) and name.endswith('/SKILL.md')
                    and name[len(prefix):].count('/') == 1})
    installer = pathlib.Path.home() / '.codex/skills/.system/skill-installer/scripts/install-skill-from-github.py'
    subprocess.run([sys.executable, str(installer), '--repo', REPO, '--ref', commit,
                    '--dest', str(DEST), '--path', *paths], check=True)
    ref_prefix = prefix + 'references/'
    for info in archive.infolist():
        if info.filename.startswith(ref_prefix) and not info.is_dir():
            relative = pathlib.PurePosixPath(info.filename[len(prefix):])
            if '..' in relative.parts:
                raise ValueError('Unsafe archive path')
            target = DEST.joinpath(*relative.parts)
            if target.exists():
                raise FileExistsError(target)
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(archive.read(info))
    (DEST / 'BLENDER-SKILLS-LICENSE.txt').write_bytes(archive.read(f'blender-skills-{commit}/LICENSE'))
    (DEST / 'blender-skills-install.json').write_text(json.dumps({
        'repository': f'https://github.com/{REPO}', 'commit': commit,
        'skills': [p.split('/')[-1] for p in paths],
        'shared_references': True
    }, indent=2) + '\n', encoding='utf-8')
    print(f'Verified {sum((DEST / p.split("/")[-1] / "SKILL.md").is_file() for p in paths)} skill entry points at commit {commit}')

if __name__ == '__main__':
    main()
