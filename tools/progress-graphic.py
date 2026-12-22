#!/usr/bin/env python3
"""Render the README progress map from progress/roadmap.json.

Writes docs/assets/progress.svg: one cell per tracked acceptance criterion,
grouped by domain and filled to its completion level, plus the milestones toward
the first playable Tutorial. Hover a cell on GitHub to see why it is scored so.

The headline is sum(weight * completion) / sum(weight) over the tracked roadmap
criteria. Weights are judgement estimates of size and completion is one of the
fixed levels described in docs/progress.md. The inventory is not fully audited,
so this is an estimate of remaining work, not a parity claim.

Uses only the standard library; it doesn't build or run the game.
"""
from __future__ import annotations

import argparse
import json
from pathlib import Path
from xml.sax.saxutils import escape

ROOT = Path(__file__).resolve().parent.parent
ROADMAP = ROOT / "progress" / "roadmap.json"
OUTPUT = ROOT / "docs" / "assets" / "progress.svg"

# The README's "Road to the first playable Tutorial" list. Keep both in sync.
MILESTONES = [
    ("Menus and settings", True),
    ("Tutorial world loads", True),
    ("Player initialization", False),
    ("Camera and controls", False),
    ("Playable Tutorial", False),
]

# Fixed completion levels in percent. 100 is reserved for verified parity,
# which only comparison receipts can establish.
LEVELS = {"not_started": (0,), "in_progress": (10, 25, 50, 75), "implemented": (90,)}
COLORS = {
    "implemented": "#2ea043",
    "in_progress": "#d29922",
    "not_started": "#30363d",
}
LABELS = {
    "implemented": "Implemented",
    "in_progress": "In progress",
    "not_started": "Not started",
}

WIDTH = 1000
PAD = 32
BG = "#0d1117"
FG = "#e6edf3"
MUTED = "#8b949e"
FONT = "-apple-system,BlinkMacSystemFont,'Segoe UI',Helvetica,Arial,sans-serif"
MONO = "ui-monospace,SFMono-Regular,'Cascadia Mono',Consolas,monospace"


def load_criteria(path: Path) -> list[dict]:
    data = json.loads(path.read_text(encoding="utf-8"))
    criteria = data["criteria"]
    for item in criteria:
        if item["state"] not in LEVELS:
            raise SystemExit(f"{item['id']}: unknown roadmap state {item['state']!r}")
        if item["progress"] not in LEVELS[item["state"]] or item["weight"] < 1:
            raise SystemExit(f"{item['id']}: progress or weight does not match its state")
    return criteria


def domains_in_order(criteria: list[dict]) -> list[tuple[str, list[dict]]]:
    groups: dict[str, list[dict]] = {}
    for item in criteria:
        groups.setdefault(item["domain"], []).append(item)
    return list(groups.items())


def text(x, y, body, size=14, fill=FG, weight=400, anchor="start", family=FONT):
    return (
        f'<text x="{x}" y="{y}" font-family="{family}" font-size="{size}" '
        f'font-weight="{weight}" fill="{fill}" text-anchor="{anchor}">{escape(body)}</text>'
    )


def completion(items: list[dict]) -> float:
    """Weighted completion percentage."""
    return sum(c["weight"] * c["progress"] for c in items) / sum(c["weight"] for c in items)


def render(criteria: list[dict]) -> str:
    total = len(criteria)
    counts = {state: sum(1 for c in criteria if c["state"] == state) for state in LEVELS}
    percent = completion(criteria)
    reached = sum(1 for _, done in MILESTONES if done)

    out: list[str] = []
    y = PAD + 30
    out.append(text(PAD, y, "GoldenEye Rust progress map", 26, weight=700))
    out.append(text(WIDTH - PAD, y, "SJBE52 rev 0 · native Windows", 14, MUTED, anchor="end"))

    # Headline numbers.
    y += 46
    out.append(text(PAD, y, f"{percent:.1f}%", 40, "#d29922", 700, family=MONO))
    out.append(text(PAD + 150, y - 18, "Estimated progress to full game", 16, weight=600))
    out.append(text(
        PAD + 150, y + 2,
        f"{total} tracked criteria, weighted by size and scored 0 to 90%",
        13, MUTED,
    ))
    out.append(text(WIDTH - PAD, y - 18, f"{reached} / {len(MILESTONES)}", 22, "#2ea043", 700, "end", MONO))
    out.append(text(WIDTH - PAD, y + 2, "milestones to a playable Tutorial", 13, MUTED, anchor="end"))

    # Overall stacked bar.
    y += 24
    bar_w = WIDTH - 2 * PAD
    out.append(f'<rect x="{PAD}" y="{y}" width="{bar_w}" height="12" rx="6" fill="{COLORS["not_started"]}"/>')
    out.append(f'<clipPath id="bar"><rect x="{PAD}" y="{y}" width="{bar_w}" height="12" rx="6"/></clipPath>')
    out.append(
        f'<rect x="{PAD}" y="{y}" width="{bar_w * percent / 100:.1f}" height="12" '
        f'fill="{COLORS["in_progress"]}" clip-path="url(#bar)"/>'
    )

    # Per-domain cell rows.
    y += 44
    out.append(text(PAD, y, "ACCEPTANCE CRITERIA BY DOMAIN", 12, MUTED, 600))
    cell, gap = 26, 6
    label_w = 150
    y += 14
    for domain, items in domains_in_order(criteria):
        out.append(text(PAD, y + 18, domain, 15, weight=600))
        for i, item in enumerate(items):
            cx = PAD + label_w + i * (cell + gap)
            tip = f'{item["title"]}: {item["progress"]}%, size {item["weight"]}. {item["basis"] or item["acceptance"]}'
            filled = cell * item["progress"] / 100
            out.append(f'<g><title>{escape(tip)}</title>')
            out.append(f'<rect x="{cx}" y="{y}" width="{cell}" height="{cell}" rx="5" fill="{COLORS["not_started"]}"/>')
            if filled:
                out.append(
                    f'<rect x="{cx}" y="{y + cell - filled:.1f}" width="{cell}" height="{filled:.1f}" '
                    f'rx="2" fill="{COLORS[item["state"]]}"/>'
                )
            out.append("</g>")
        out.append(text(
            WIDTH - PAD, y + 18,
            f"{completion(items):.0f}%  ({len(items)})", 14, MUTED, anchor="end", family=MONO,
        ))
        y += cell + 10

    # Milestone track.
    y += 30
    out.append(text(PAD, y, "ROAD TO THE FIRST PLAYABLE TUTORIAL", 12, MUTED, 600))
    y += 34
    col = (WIDTH - 2 * PAD) / len(MILESTONES)
    centers = [PAD + col * (i + 0.5) for i in range(len(MILESTONES))]
    out.append(
        f'<line x1="{centers[0]:.1f}" y1="{y}" x2="{centers[-1]:.1f}" y2="{y}" '
        f'stroke="{COLORS["not_started"]}" stroke-width="4"/>'
    )
    if reached > 1:
        out.append(
            f'<line x1="{centers[0]:.1f}" y1="{y}" x2="{centers[reached - 1]:.1f}" y2="{y}" '
            f'stroke="#2ea043" stroke-width="4"/>'
        )
    for i, ((name, done), mx) in enumerate(zip(MILESTONES, centers)):
        current = i == reached
        fill = "#2ea043" if done else ("#d29922" if current else BG)
        stroke = "#2ea043" if done else ("#d29922" if current else MUTED)
        out.append(f'<circle cx="{mx:.1f}" cy="{y}" r="9" fill="{fill}" stroke="{stroke}" stroke-width="3"/>')
        shade = FG if done or current else MUTED
        out.append(text(f"{mx:.1f}", y + 30, name, 13, shade, 600 if current else 400, "middle"))
        if current:
            out.append(text(f"{mx:.1f}", y + 47, "current work", 11, "#d29922", anchor="middle"))

    # Legend and scope note.
    y += 86
    lx = PAD
    for state in ("implemented", "in_progress", "not_started"):
        out.append(f'<rect x="{lx}" y="{y - 11}" width="12" height="12" rx="3" fill="{COLORS[state]}"/>')
        label = f"{LABELS[state]} ({counts[state]})"
        out.append(text(lx + 18, y, label, 12, MUTED))
        lx += 34 + 7 * len(label)
    out.append(text(
        WIDTH - PAD, y,
        "Cell fill shows completion. An estimate, not verified parity.", 12, MUTED, anchor="end",
    ))
    height = y + PAD

    head = (
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{WIDTH}" height="{height}" '
        f'viewBox="0 0 {WIDTH} {height}" role="img" '
        f'aria-label="Estimated progress {percent:.1f}% across {total} weighted criteria; '
        f'{reached} of {len(MILESTONES)} milestones to a playable Tutorial">'
        f'<rect width="{WIDTH}" height="{height}" rx="12" fill="{BG}"/>'
    )
    return head + "".join(out) + "</svg>\n"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--check", action="store_true", help="fail if the committed SVG is out of date")
    args = parser.parse_args()
    svg = render(load_criteria(ROADMAP))
    if args.check:
        current = OUTPUT.read_text(encoding="utf-8") if OUTPUT.exists() else ""
        if current != svg:
            print(f"{OUTPUT.relative_to(ROOT)} is stale; run python tools/progress-graphic.py")
            return 1
        print("Progress graphic is current.")
        return 0
    OUTPUT.parent.mkdir(parents=True, exist_ok=True)
    OUTPUT.write_text(svg, encoding="utf-8", newline="\n")
    print(f"Wrote {OUTPUT.relative_to(ROOT)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
