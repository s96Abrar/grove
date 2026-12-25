"""scripts/stirro: links both apps read back unchanged, and the Linux commands that need no app."""
import importlib.machinery
import importlib.util
import json
import os
import pathlib
import subprocess
import sys
import tempfile
import urllib.parse

ROOT = pathlib.Path(__file__).resolve().parents[1]
loader = importlib.machinery.SourceFileLoader('stirro_cli', str(ROOT / 'scripts' / 'stirro'))
spec = importlib.util.spec_from_loader('stirro_cli', loader)
cli = importlib.util.module_from_spec(spec)
loader.exec_module(cli)

url = cli.link('open', {'path': "/home/me/my repo é+'x'"})
assert url == 'stirro://open?path=%2Fhome%2Fme%2Fmy%20repo%20%C3%A9%2B%27x%27', url
assert urllib.parse.unquote(url.split('=', 1)[1]) == "/home/me/my repo é+'x'"
assert cli.link('new-tab', {}) == 'stirro://new-tab'
assert cli.link('split', {'direction': 'vertical', 'path': '/w'}) == 'stirro://split?direction=vertical&path=%2Fw'
if sys.platform.startswith('linux'):
    with tempfile.TemporaryDirectory() as state:
        saved = pathlib.Path(state) / 'stirro' / 'workspace.json'
        saved.parent.mkdir()
        saved.write_text(json.dumps({'roots': ['/r'], 'tabs': {}}))
        output = subprocess.run([sys.executable, str(ROOT / 'scripts' / 'stirro'), 'list'], env=dict(os.environ, XDG_STATE_HOME=state), capture_output=True, text=True, check=True)
        assert json.loads(output.stdout)['roots'] == ['/r'], output.stdout
print('PASS: stirro CLI links and Linux list')
