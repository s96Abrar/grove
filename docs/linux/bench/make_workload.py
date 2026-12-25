"""Deterministic ~20 MB of coding-agent-like terminal output (SGR colours, box drawing, CJK/emoji, cursor moves)."""
import random, sys
random.seed(7)
words = "the quick agent reads Sources/Stirro/Workspace.swift and edits func status for worktree branch".split()
out, size = [], 0
while size < 20_000_000:
    r = random.random()
    if r < 0.5: line = "\x1b[3%dm%s\x1b[0m %s" % (random.randint(1, 7), random.choice(words), " ".join(random.choices(words, k=12)))
    elif r < 0.7: line = "│ " + "─" * random.randint(10, 60) + " ✻ ⎿ ❯ " + "é ü 中文 🙂"
    elif r < 0.85: line = "\x1b[2K\r\x1b[1;32m✓\x1b[0m Step %d \x1b[38;2;200;120;50m%s\x1b[0m" % (random.randint(0, 999), " ".join(random.choices(words, k=6)))
    else: line = "\x1b[%d;%dH\x1b[7m%s\x1b[27m\x1b[K" % (random.randint(1, 40), random.randint(1, 100), " ".join(random.choices(words, k=5)))
    b = (line + "\r\n").encode(); out.append(b); size += len(b)
open(sys.argv[1], "wb").write(b"".join(out))
