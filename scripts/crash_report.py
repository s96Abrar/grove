"""Reads the report macOS writes when the app crashes, so a failed launch check says where it stopped."""
import json
import pathlib
import time

REPORTS = pathlib.Path.home() / 'Library' / 'Logs' / 'DiagnosticReports'


def summarize(text):
    """The reason and the crashed thread's frames from an .ips report: one JSON header line, then a JSON body."""
    body = json.loads(text.split('\n', 1)[1])
    images = body.get('usedImages', [])
    lines = [f"Crash report: {body.get('exception', {})} {body.get('termination', {})}"]
    lines += [f'  {image}: {message}' for image, messages in body.get('asi', {}).items() for message in messages]
    thread = next((t for t in body.get('threads', []) if t.get('triggered')), {})
    lines.append(f"Crashed thread: {thread.get('name') or thread.get('queue') or 'unnamed'}")
    for frame in thread.get('frames', []):
        index = frame.get('imageIndex', -1)
        image = images[index].get('name', '?') if 0 <= index < len(images) else '?'
        source = f" ({frame['sourceFile']}:{frame.get('sourceLine', '?')})" if 'sourceFile' in frame else ''
        lines.append(f"  {image}  {frame.get('symbol', hex(frame.get('imageOffset', 0)))} + {frame.get('symbolLocation', 0)}{source}")
    return '\n'.join(lines)


def crash_report(pid, timeout=20):
    """The summary for the process `pid`; macOS writes the report a few seconds after the crash."""
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        for path in sorted(REPORTS.glob('Stirro*.ips'), key=lambda p: p.stat().st_mtime, reverse=True)[:5]:
            try:
                text = path.read_text(errors='replace')
                if json.loads(text.split('\n', 1)[1]).get('pid') == pid:
                    return summarize(text)
            except (OSError, ValueError, IndexError):
                pass  # still being written
        time.sleep(0.5)
    return f'No crash report for process {pid} in {REPORTS}'
