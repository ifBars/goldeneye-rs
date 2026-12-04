#!/usr/bin/env python3
"""Render the README progress map from progress/roadmap.json.

Writes docs/assets/progress.svg: one cell per tracked acceptance criterion,
grouped by domain and coloured by roadmap state, plus the milestones toward the
first playable Tutorial. Hover a cell on GitHub to see its title and state.

The headline score has a fixed, named denominator: the tracked roadmap criteria.
An implemented criterion counts 1, an in-progress criterion counts 0.5 and a
not-started criterion counts 0. The roadmap is an incomplete scope inventory, so
this is not a whole-game completion percentage or a parity claim.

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

WEIGHTS = {"implemented": 1.0, "in_progress": 0.5, "not_started": 0.0}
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
        if item["state"] not in WEIGHTS:
            raise SystemExit(f"{item['id']}: unknown roadmap state {item['state']!r}")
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


def render(criteria: list[dict]) -> str:
    total = len(criteria)
    counts = {state: sum(1 for c in criteria if c["state"] == state) for state in WEIGHTS}
    score = sum(WEIGHTS[c["state"]] for c in criteria)
    percent = 100.0 * score / total if total else 0.0
    reached = sum(1 for _, done in MILESTONES if done)

    out: list[str] = []
    y = PAD + 30
    out.append(text(PAD, y, "GoldenEye Rust progress map", 26, weight=700))
    out.append(text(WIDTH - PAD, y, "SJBE52 rev 0 · native Windows", 14, MUTED, anchor="end"))

    # Headline numbers.
    y += 46
    out.append(text(PAD, y, f"{percent:.1f}%", 40, "#d29922", 700, family=MONO))
    out.append(text(PAD + 150, y - 18, "Roadmap progress", 16, weight=600))
    out.append(text(
        PAD + 150, y + 2,
        f"{score:g} / {total} tracked criteria · implemented = 1, in progress = 0.5",
        13, MUTED,
    ))
    out.append(text(WIDTH - PAD, y - 18, f"{reached} / {len(MILESTONES)}", 22, "#2ea043", 700, "end", MONO))
    out.append(text(WIDTH - PAD, y + 2, "milestones to a playable Tutorial", 13, MUTED, anchor="end"))

    # Overall stacked bar.
    y += 24
    bar_w = WIDTH - 2 * PAD
    x = PAD
    out.append(f'<rect x="{PAD}" y="{y}" width="{bar_w}" height="12" rx="6" fill="{COLORS["not_started"]}"/>')
    out.append(f'<clipPath id="bar"><rect x="{PAD}" y="{y}" width="{bar_w}" height="12" rx="6"/></clipPath>')
    out.append('<g clip-path="url(#bar)">')
    for state in ("implemented", "in_progress"):
        w = bar_w * counts[state] / total if total else 0
        if w:
            out.append(f'<rect x="{x:.1f}" y="{y}" width="{w:.1f}" height="12" fill="{COLORS[state]}"/>')
        x += w
    out.append("</g>")

    # Per-domain cell rows.
    y += 44
    out.append(text(PAD, y, "ACCEPTANCE CRITERIA BY DOMAIN", 12, MUTED, 600))
    cell, gap = 26, 6
    label_w = 150
    y += 14
    for domain, items in domains_in_order(criteria):
        done = sum(WEIGHTS[c["state"]] for c in items)
        out.append(text(PAD, y + 18, domain, 15, weight=600))
        for i, item in enumerate(items):
            cx = PAD + label_w + i * (cell + gap)
            tip = f'{item["title"]}: {LABELS[item["state"]]} — {item["acceptance"]}'
            out.append(
                f'<rect x="{cx}" y="{y}" width="{cell}" height="{cell}" rx="5" '
                f'fill="{COLORS[item["state"]]}"><title>{escape(tip)}</title></rect>'
            )
        out.append(text(
            WIDTH - PAD, y + 18,
            f"{100.0 * done / len(items):.0f}%  ({len(items)})", 14, MUTED, anchor="end", family=MONO,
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
        "Scope inventory, not whole-game completion or verified parity.", 12, MUTED, anchor="end",
    ))
    height = y + PAD

    head = (
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{WIDTH}" height="{height}" '
        f'viewBox="0 0 {WIDTH} {height}" role="img" '
        f'aria-label="Roadmap progress {percent:.1f}% of {total} tracked criteria; '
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
