"""Writes the static mockups of design version 2 to design/v2/screens/*.html.

The mockups are plain HTML files with no framework and no network request.
This script exists so that each screen uses the same top bar, the same icons
and the same sample data. The output is the same on each run.
design/v2/check.py fails if a file in screens/ is not equal to this output.

Text rules of the design (check.py enforces them):
- A label has 1 to 3 words. A screen has no sentence.
- An explanation is the tooltip of a help glyph: help_tip().
- Data (clip titles, games, sizes, times, paths) has the attribute data-content.
- On a sheet (components, tray icons, index), text about the design has data-doc.

Usage: python design/v2/build.py
Only the Python standard library is necessary.
"""

from __future__ import annotations

import itertools
import math
import random
import sys
from html import escape
from pathlib import Path

SCREENS = Path(__file__).resolve().parent / "screens"

# ---------------------------------------------------------------- icons

# Each icon is one path on a 16 x 16 grid. The paths use straight lines only
# (M, L, H, V, Z) and fill with the even-odd rule. check.py fails on a curve.


def _star(scale: float = 1.0) -> str:
    points = []
    for index in range(10):
        radius = (7.2 if index % 2 == 0 else 3.0) * scale
        angle = math.pi * (index / 5 - 0.5)
        points.append(f"{8 + radius * math.cos(angle):.2f} {8.6 + radius * math.sin(angle):.2f}")
    return "M" + " L".join(points) + " Z"


ICONS = {
    "check": "M1.5 8.5 L3.5 6.5 L6.5 9.5 L12.5 3.5 L14.5 5.5 L6.5 13.5 Z",
    "cross": "M3.4 2 L8 6.6 L12.6 2 L14 3.4 L9.4 8 L14 12.6 L12.6 14 L8 9.4 L3.4 14 L2 12.6 L6.6 8 L2 3.4 Z",
    "bang": "M7 2 H9 V10 H7 Z M7 12 H9 V14 H7 Z",
    "info": "M7 2 H9 V4 H7 Z M7 6 H9 V14 H7 Z",
    "more": "M2 6.5 H5 V9.5 H2 Z M6.5 6.5 H9.5 V9.5 H6.5 Z M11 6.5 H14 V9.5 H11 Z",
    "star": _star(),
    "star-off": _star() + " " + _star(0.58),
    "play": "M4 2 L13 8 L4 14 Z",
    "back": "M7 3 L2 8 L7 13 L8.4 11.6 L5.8 9 H14 V7 H5.8 L8.4 4.4 Z",
    "down": "M3 6 H13 L8 11 Z",
    "plus": "M7 2 H9 V7 H14 V9 H9 V14 H7 V9 H2 V7 H7 Z",
    "bin": "M2 3 H6 V1.5 H10 V3 H14 V5 H2 Z M3 6 H13 V14.5 H3 Z M5.5 8 V12.5 H7 V8 Z M9 8 V12.5 H10.5 V8 Z",
    "volume": "M1.5 6 H4.5 L8.5 2 V14 L4.5 10 H1.5 Z M10.5 5 H12 V11 H10.5 Z M13.5 3 H15 V13 H13.5 Z",
    "mute": "M1.5 6 H4.5 L8.5 2 V14 L4.5 10 H1.5 Z M10.25 6.5 L11.25 5.5 L12.75 7 L14.25 5.5 L15.25 6.5 L13.75 8 L15.25 9.5 L14.25 10.5 L12.75 9 L11.25 10.5 L10.25 9.5 L11.75 8 Z",
    # Recorder states: the same shapes as the tray icons.
    "state-off": "M1 1 H15 V15 H1 Z M3 3 V13 H13 V3 Z",
    "state-buffering": "M1 1 H15 V15 H1 Z M3 3 V13 H13 V3 Z M5 5 H11 V11 H5 Z",
    "state-saving": "M1 1 H15 V15 H1 Z M7 4 V8 H4 L8 12 L12 8 H9 V4 Z",
    "state-error": "M8 1 L15.5 14.5 H0.5 Z M7 6 V10 H9 V6 Z M7 11.5 V13.5 H9 V11.5 Z",
    # A job of the export queue that the user cancelled.
    "minus": "M3 7 H13 V9 H3 Z",
    # The recorder waits for a game (section 17): the 4 corners of the frame of Off. The proposed tray icon has the same shape.
    "state-auto": "M1 1 H6 V3 H3 V6 H1 Z M10 1 H15 V6 H13 V3 H10 Z M13 10 H15 V15 H10 V13 H13 Z M1 10 H3 V13 H6 V15 H1 Z",
    # The edited version of a clip (section 16): a pencil, on a size badge and in the Copy button of the editor.
    "edit": "M11.5 1.5 L14.5 4.5 L13 6 L10 3 Z M9 4 L12 7 L5.5 13.5 L1.5 14.5 L2.5 10.5 Z",
}


def ico(name: str) -> str:
    return f'<svg class="ico" viewBox="0 0 16 16" aria-hidden="true"><path fill-rule="evenodd" d="{ICONS[name]}"/></svg>'


# ---------------------------------------------------------------- small parts

_tip_numbers = itertools.count(1)


def data(text: str, cls: str = "") -> str:
    """Marks data, so that the word limit of check.py does not apply to it."""
    class_html = f' class="{cls}"' if cls else ""
    return f"<span{class_html} data-content>{text}</span>"


def help_tip(subject: str, text: str, cls: str = "", is_open: bool = False) -> str:
    """A help glyph with its tooltip. `text` is one sentence. `is_open` shows the tooltip in a mockup."""
    number = next(_tip_numbers)
    classes = "help" + (f" {cls}" if cls else "") + (" is-open" if is_open else "")
    return (
        f'<span class="{classes}"><button class="help-glyph" type="button" aria-label="Help: {subject}" '
        f'aria-describedby="tip-{number}">?</button><span class="tip" role="tooltip" id="tip-{number}">{text}</span></span>'
    )


def hint(text: str) -> str:
    return f'<span class="hint">{text}</span>'


def kbd(*keys: str) -> str:
    return "+".join(f'<span class="kbd">{key}</span>' for key in keys)


def badge(size: str, limit: str, over: bool = False, edited: bool = False) -> str:
    """The size badge: a symbol and "18.4/20 MB". A screen reader gets a word for the symbol.

    `edited`: the file is the edited version of a clip (section 16), so the badge starts with the pencil cell.
    """
    kind, icon, word = ("over", "cross", "Over the limit") if over else ("ok", "check", "Fits")
    edit = f'<span class="badge-edit">{ico("edit")}</span>' if edited else ""
    spoken = f"Edited, {word.lower()}" if edited else word
    return (
        f'<span class="badge-size badge-size--{kind}">{edit}<span class="badge-mark">{ico(icon)}</span>'
        f'<span class="badge-text" data-content><span class="visually-hidden">{spoken}: </span>{size}/{limit}</span></span>'
    )


MARKS = {
    "ok": ("check", "", "OK"),
    "fail": ("cross", " mark--inv", "Failed"),
    "error": ("state-error", " mark--inv", "Error"),
    "warning": ("bang", " mark--mid", "Warning"),
    "info": ("info", "", "Info"),
    "wait": ("more", " mark--wait", "Waiting"),
}


def mark(kind: str) -> str:
    icon, cls, word = MARKS[kind]
    return f'<span class="mark{cls}" role="img" aria-label="{word}">{ico(icon)}</span>'


def infobar(kind: str, title: str, detail: str = "", tip: str = "", actions: str = "", role: str = "alert", tip_cls: str = "") -> str:
    return (
        f'<div class="infobar{" infobar--error" if kind == "error" else ""}" role="{role}">{mark(kind)}'
        f'<span class="infobar-title">{title}</span>'
        + (data(detail, "infobar-data") if detail else "")
        + (help_tip(title, tip, tip_cls) if tip else "")
        + (f'<div class="infobar-actions">{actions}</div>' if actions else "")
        + "</div>"
    )


def button(label: str, key: str = "", cls: str = "", attrs: str = "", icon: str = "") -> str:
    icon_html = ico(icon) if icon else ""
    label_html = f"<span>{label}</span>" if "btn--block" in cls else label
    return (
        f'<button class="btn{" " + cls if cls else ""}" type="button"{" " + attrs if attrs else ""}>'
        f'{icon_html}{label_html}{hint(key) if key else ""}</button>'
    )


def icon_button(icon: str, label: str, key: str = "", cls: str = "", attrs: str = "") -> str:
    """A button with a symbol and no word. The aria-label gives the name."""
    title = f"{label} ({key})" if key else label
    return (
        f'<button class="icon-btn{" " + cls if cls else ""}" type="button" aria-label="{label}" title="{title}"'
        f'{" " + attrs if attrs else ""}>{ico(icon)}{hint(key) if key else ""}</button>'
    )


def switch(aria: str, on: bool, label: str = "", disabled: bool = False) -> str:
    label_html = f"<span>{label}</span>" if label else ""
    return (
        f'<label class="switch">{label_html}<input class="visually-hidden" type="checkbox" role="switch" aria-label="{aria}"'
        f'{" checked" if on else ""}{" disabled" if disabled else ""}>'
        '<span class="switch-cells" aria-hidden="true"><span class="switch-cell switch-cell--off">Off</span>'
        '<span class="switch-cell switch-cell--on">On</span></span></label>'
    )


def select(value: str, aria: str) -> str:
    return f'<button class="select" type="button" aria-haspopup="listbox" aria-label="{aria}">{data(value)}{ico("down")}</button>'


def segmented(options: list[str], selected: str, aria: str) -> str:
    cells = "".join(
        f'<button class="segment" type="button" role="radio" aria-checked="{"true" if option == selected else "false"}">{option}</button>'
        for option in options
    )
    return f'<div class="segmented" role="radiogroup" aria-label="{aria}">{cells}</div>'


def slider(percent: int, aria: str, small: bool = False) -> str:
    return (
        f'<div class="slider{" slider--small" if small else ""}" role="slider" tabindex="0" aria-label="{aria}" '
        f'aria-valuenow="{percent}" aria-valuemin="0" aria-valuemax="100"><div class="slider-track"></div>'
        f'<div class="slider-fill" style="width: {percent}%"></div><div class="slider-thumb" style="left: {percent}%"></div></div>'
    )


def menu(items: list, cls: str = "", aria: str = "Menu") -> str:
    """Each item: (label, key hint, state) or (label, key hint, state, title). None is a separator.

    State: "", "active", "checked" or "disabled".
    """
    rows = []
    for item in items:
        if item is None:
            rows.append('<div class="menu-separator" role="separator"></div>')
            continue
        label, key, state, *more = item
        extra = " is-active" if state == "active" else ""
        checked = ' aria-checked="true"' if state == "checked" else ""
        disabled = ' aria-disabled="true"' if state == "disabled" else ""
        title = f' title="{more[0]}"' if more else ""
        end = ico("check") if state == "checked" else hint(key) if key else ""
        rows.append(f'<div class="menu-item{extra}" role="menuitem" tabindex="-1"{checked}{disabled}{title}><span>{label}</span>{end}</div>')
    return f'<div class="menu{" " + cls if cls else ""}" role="menu" aria-label="{aria}">{"".join(rows)}</div>'


def keys_list(items: list[tuple[str, str]]) -> str:
    """The list that the Keys button opens."""
    rows = "".join(f"<dt>{key}</dt><dd>{label}</dd>" for key, label in items)
    return f'<dl class="keys-list" aria-label="Keys">{rows}</dl>'


# ---------------------------------------------------------------- page shell

# state: (icon, text on the screen, full text for the tooltip and the screen reader, class)
STATUS = {
    "buffering": ("state-buffering", "Valorant · 30 s · 20 MB", "Buffering: Valorant, 30 s, 20 MB", ""),
    "off": ("state-off", "Off", "Off. Starts when a game has focus.", ""),
    "saving": ("state-saving", "Saving", "Saving clip", ""),
    "error": ("state-error", "Encoder stopped", "Error: Encoder stopped", " status--error"),
    "save-error": ("state-error", "Disk full", "Error: the disk is full", " status--error"),
}


def status(kind: str) -> str:
    icon, text, full, cls = STATUS[kind]
    return f'<div class="status{cls}" role="status" aria-label="{full}" title="{full}">{ico(icon)}{data(text)}</div>'


def topbar(active: str, state: str = "buffering", status_html: str = "", switch_html: str = "") -> str:
    """`status_html` and `switch_html`: a recorder status and a Buffer switch other than those of version 2 (section 17)."""
    def tab(name: str, label: str, key: str, href: str) -> str:
        current = ' aria-current="page"' if name == active else ""
        return f'<a class="tab" href="{href}" title="{label} ({key})"{current}>{label}</a>'

    if active == "setup":
        return '<header class="topbar"><span class="brand">fn8</span><span class="topbar-title">Setup</span></header>'
    buffer_on = state in ("buffering", "saving", "save-error")
    return (
        '<header class="topbar"><span class="brand">fn8</span><nav class="tabs" aria-label="Screens">'
        + tab("library", "Library", "Ctrl+1", "library.html")
        + tab("settings", "Settings", "Ctrl+,", "settings.html")
        + "</nav>"
        + (status_html or status(state))
        + (switch_html or switch("Buffer", buffer_on, "Buffer"))
        + "</header>"
    )


def statusbar(mode: str, left: str = "", keys: bool = True, queue: str = "") -> str:
    """`queue`: the Queue button of the export queue (queue_button), at the left of Keys."""
    end = f'<span class="statusbar-end">{queue}{button("Keys", "?", attrs=EXPANDS)}</span>' if keys else ""
    return f'<footer class="statusbar"><span class="statusbar-mode">{mode}</span>{left}{end}</footer>'


def page(title: str, body: str, sheet: bool = False) -> str:
    """One page with the style sheets of the design."""
    body_attrs = 'class="sheet" data-sheet' if sheet else 'class="app"'
    return (
        "<!doctype html>\n"
        '<html lang="en">\n'
        "<head>\n"
        '<meta charset="utf-8">\n'
        f"<title>fn8 v2 mockup: {title}</title>\n"
        '<meta name="viewport" content="width=1280">\n'
        '<link rel="stylesheet" href="../tokens.css">\n'
        '<link rel="stylesheet" href="../components.css">\n'
        '<link rel="stylesheet" href="mock.css">\n'
        '<script src="mock.js"></script>\n'
        "</head>\n"
        f"<body {body_attrs}>\n{body}\n</body>\n"
        "</html>\n"
    )


# ---------------------------------------------------------------- library

CURRENT = ' aria-current="true"'
SELECTED = ' aria-selected="true"'
EXPANDS = 'aria-haspopup="true"'
OPENS_MENU = 'aria-haspopup="menu"'

GAMES = [
    ("Valorant", 61),
    ("Counter-Strike 2", 38),
    ("Rocket League", 22),
    ("Elden Ring", 9),
    ("Helldivers 2", 8),
    ("Overwatch 2", 6),
    ("Apex Legends", 4),
]

SCENES = {
    "Valorant": "valorant footage--hud",
    "Counter-Strike 2": "cs2 footage--hud",
    "Rocket League": "rocketleague",
    "Elden Ring": "eldenring footage--bars",
    "Helldivers 2": "helldivers footage--hud",
    "Overwatch 2": "overwatch footage--hud",
    "Apex Legends": "apex footage--hud",
}

FILE_DAY = {"Today": "2026-12-04", "Yesterday": "2026-12-03", "Wed 2 Dec": "2026-12-02", "Tue 1 Dec": "2026-12-01"}

TIP_STORAGE_CAP = "Over the cap, fn8 moves the oldest clips to the Recycle Bin, but favorites stay."
TIP_STORAGE_NONE = "No storage cap is set, so fn8 never deletes clips."

LIBRARY_KEYS = [
    ("Enter", "Edit"),
    ("Space", "Select"),
    ("Ctrl+C", "Copy"),
    ("F", "Favorite"),
    ("F2", "Rename"),
    ("Del", "Delete"),
    ("Ctrl+Z", "Undo"),
    ("Ctrl+A", "Select all"),
    ("/", "Search"),
    ("Ctrl+,", "Settings"),
]

CARD_MENU = [
    ("Copy", "Ctrl+C", "active"),
    ("Edit", "Enter", ""),
    ("Select", "Space", ""),
    ("Favorite", "F", ""),
    ("Rename", "F2", ""),
    ("Folder", "", ""),
    None,
    ("Delete", "Del", ""),
]


def clip(title: str | None, game: str, time: str, length: str, size: str, limit: str = "20 MB", **flags: bool) -> dict:
    return {"title": title, "game": game, "time": time, "length": length, "size": size, "limit": limit, **flags}


DAYS = [
    (
        "Today",
        [
            clip("Clutch 1v3 on Ascent", "Valorant", "21:30", "0:30", "18.4", favorite=True),
            clip(None, "Valorant", "21:12", "0:30", "18.9"),
            clip("Ace on Mirage", "Counter-Strike 2", "20:47", "0:30", "21.3", over=True),
            clip("Ceiling shot", "Rocket League", "19:58", "0:30", "17.6"),
        ],
    ),
    (
        "Yesterday",
        [
            clip("Malenia, finally", "Elden Ring", "23:05", "1:00", "47.1", "50 MB", favorite=True),
            clip(None, "Counter-Strike 2", "22:41", "0:30", "18.7"),
            clip(None, "Helldivers 2", "21:15", "0:30", "19.2"),
            clip("Double save", "Rocket League", "20:02", "0:15", "9.6"),
        ],
    ),
    (
        "Wed 2 Dec",
        [
            clip("Widow 4k", "Overwatch 2", "22:10", "0:30", "18.8"),
            clip(None, "Apex Legends", "21:44", "0:30", "19.4"),
            clip("Flick", "Valorant", "20:31", "0:30", "18.2"),
            clip(None, "Valorant", "20:05", "0:30", "18.5"),
        ],
    ),
]


def marked(text: str, query: str) -> str:
    """Puts the found part of a search in a mark element."""
    position = text.lower().find(query.lower()) if query else -1
    if position < 0:
        return escape(text)
    end = position + len(query)
    return f"{escape(text[:position])}<mark>{escape(text[position:end])}</mark>{escape(text[end:])}"


def card(item: dict, day: str = "Today", state: str = "", query: str = "", foot: str = "") -> str:
    """One clip card. `state` is a list of state classes for the mockup, for example "is-hover".

    The flag `edited` of the item: the card shows the edited version of the clip (section 16).
    """
    title, game, over = item["title"], item["game"], item.get("over", False)
    favorite = item.get("favorite", False)
    edited = item.get("edited", False)
    line1 = marked(title or game, query)
    line2 = f"{marked(game, query)} · {item['time']}" if title else item["time"]
    seconds = int(item["length"].split(":")[0]) * 60 + int(item["length"].split(":")[1])
    megabytes = f'{item["size"]} of {item["limit"].split()[0]} megabytes'
    label = f"{title + ', ' if title else ''}{game}, {seconds} seconds, {megabytes}{', over the limit' if over else ''}"
    file_name = f"{game} {FILE_DAY.get(day, '2026-12-01')} {item['time'].replace(':', '-')}-33.mp4"
    tooltip = f"{file_name} · 1600 x 900 · 60 fps"
    favorite_label = "Unfavorite" if favorite else "Favorite"
    if not foot:
        if over:
            main = button("Fit", cls="btn--primary", attrs=f'aria-label="Fit {item["limit"]}" title="Fit {item["limit"]}"')
        elif item.get("copied"):
            main = button("Copied", icon="check", attrs='aria-live="polite"')
        else:
            main = button("Copy")
        foot = f'{badge(item["size"], item["limit"], over, edited)}{main}'
    if edited:
        label += ", edited"
        tooltip += f' · Edited, original {item["original"]}'
    if "is-rename" in state:
        line1 = f'<input class="input input--title is-focus" type="text" value="{escape(title or "")}" maxlength="80" aria-label="Clip title">'
    selected = "is-selected" in state
    return (
        f'<article class="clip-card{" " + state if state else ""}" tabindex="0" aria-label="{escape(label)}" title="{escape(tooltip)}"'
        f'{SELECTED if selected else ""}>'
        f'<div class="thumb"><div class="footage footage--{SCENES[game]}"></div>'
        f'<label class="thumb-cell thumb-select"><input class="visually-hidden" type="checkbox" aria-label="Select"{" checked" if selected else ""}>'
        f'<span class="check-mark">{ico("check")}</span></label>'
        f'<button class="thumb-cell thumb-fav" type="button" aria-label="{favorite_label}" title="{favorite_label} (F)" '
        f'aria-pressed="{"true" if favorite else "false"}">{ico("star" if favorite else "star-off")}</button>'
        f'<button class="thumb-cell thumb-more" type="button" aria-label="More" title="More" aria-haspopup="menu">{ico("more")}</button>'
        f'{data(item["length"], "thumb-cell thumb-length")}</div>'
        f'<div class="card-body"><h3 class="card-title" data-content>{line1}</h3><p class="card-meta" data-content>{line2}</p></div>'
        f'<div class="card-foot">{foot}</div></article>'
    )


def storage(cap: bool) -> str:
    if cap:
        return (
            f'<div class="storage"><span class="label">Storage{help_tip("Storage", TIP_STORAGE_CAP, "help--up")}</span>'
            f'{data("3.2/50 GB")}'
            '<div class="progress" role="progressbar" aria-label="Storage" aria-valuenow="6" aria-valuemin="0" aria-valuemax="100">'
            '<div class="progress-fill" style="width: 6.4%"></div></div></div>'
        )
    return f'<div class="storage"><span class="label">Storage{help_tip("Storage", TIP_STORAGE_NONE, "help--up")}</span>{data("0.0 GB")}</div>'


def sidebar_library(current: str = "All games", cap: bool = True, games: list | None = None, total: int = 148) -> str:
    rows = [("All games", total)] + (GAMES if games is None else games)
    items = "".join(
        f'<li><a class="nav-item" href="library.html"{CURRENT if name == current else ""}>'
        f'{data(name) if name != "All games" else "<span>All games</span>"}{data(str(count), "nav-count")}</a></li>'
        for name, count in rows
    )
    return (
        '<aside class="sidebar" aria-label="Games"><nav class="sidebar-section"><span class="label">Games</span>'
        f"<ul>{items}</ul></nav>{storage(cap)}</aside>"
    )


def toolbar(query: str = "", count: str = "") -> str:
    return (
        '<div class="toolbar" role="toolbar" aria-label="Clips">'
        f'<label class="search{" is-focus" if query else ""}"><span class="kbd">/</span>'
        f'<input type="text" placeholder="Search" value="{escape(query)}" aria-label="Search clips"></label>'
        f"{select('Newest', 'Sort')}"
        f'<button class="btn" type="button" aria-pressed="false" aria-label="Favorites only" title="Favorites only">{ico("star-off")}{data("12")}</button>'
        + (f'<div class="toolbar-end">{data(count, "toolbar-count")}</div>' if count else "")
        + "</div>"
    )


FOLDER_LINK = '<button class="link path" type="button" aria-label="Open folder" title="Open folder" data-content>C:\\Users\\Sam\\Videos\\fn8</button>'


def day_header(name: str, count: int) -> str:
    return f'<h2 class="day-header"><span class="label">{name}</span>{data(str(count), "day-meta")}</h2>'


def library(
    title: str,
    state: str = "buffering",
    bar: str = "",
    tool: str = "",
    grid: str = "",
    extra: str = "",
    mode: str = "Library",
    selecting: bool = False,
    overlay: str = "",
    queue: str = "",
    top: str = "",
) -> str:
    """`overlay`: a part that lies on the screen, above the status bar (the queue). `queue`: the Queue button.

    `top`: a top bar other than that of version 2 (section 17).
    """
    if not grid:
        grid = grid_with({}, selecting=selecting)
    body = (
        (top or topbar("library", state))
        + '<main class="screen"><div class="library-body">'
        + sidebar_library()
        + f'<section class="library-main" aria-label="Clips">{tool or toolbar()}{bar}<div class="clip-scroll">{grid}</div>{extra}</section>'
        + f"</div>{overlay}"
        + statusbar(mode, FOLDER_LINK, queue=queue)
        + "</main>"
    )
    return page(title, body)


def grid_with(states: dict[str, str], overrides: dict[str, dict] | None = None, selecting: bool = False, days: list | None = None, query: str = "") -> str:
    """The clip grid. `states` gives a state class to a clip, by its title or by "game time"."""
    overrides = overrides or {}
    html = ""
    for name, clips in days or DAYS:
        cards = ""
        for item in clips:
            key = item["title"] or f'{item["game"]} {item["time"]}'
            cards += card({**item, **overrides.get(key, {})}, name, states.get(key, ""), query)
        html += day_header(name, len(clips)) + f'<div class="clip-grid{" is-selecting" if selecting else ""}">{cards}</div>'
    return html


def snackbar(icon: str, text: str, keys: str = "", actions: str = "") -> str:
    keys_html = f'<span class="snackbar-keys">{keys}</span>' if keys else ""
    return (
        f'<div class="snackbar" role="status">{ico(icon) if icon else ""}<span>{text}</span>{keys_html}{actions}'
        f'{icon_button("cross", "Close", cls="icon-btn--quiet")}</div>'
    )


def library_default() -> str:
    grid = grid_with({"Clutch 1v3 on Ascent": "is-hover"}, {"Ceiling shot": {"copied": True}})
    return library("Library", grid=grid, extra=snackbar("check", "Copied", kbd("Ctrl", "V")))


def library_select() -> str:
    states = {"Clutch 1v3 on Ascent": "is-selected", "Ace on Mirage": "is-selected is-focus", "Malenia, finally": "is-selected"}
    over = (
        f'<span class="badge-size badge-size--over" title="1 clip is over its limit"><span class="badge-mark">{ico("cross")}</span>'
        '<span class="badge-text" data-content><span class="visually-hidden">Over the limit: </span>1</span></span>'
    )
    tool = (
        '<div class="toolbar toolbar--selection" role="toolbar" aria-label="Selected clips">'
        f'<span class="selection-count">{data("3")}selected</span>{data("86.8 MB", "toolbar-count")}{over}'
        + button("Copy", "Ctrl+C", "btn--primary")
        + icon_button("star-off", "Favorite", "F")
        + button("Fit", attrs='title="Fit each selected clip that is over its limit"')
        + icon_button("bin", "Delete", "Del")
        + '<div class="toolbar-end">'
        + icon_button("cross", "Clear selection", "Esc", "icon-btn--quiet")
        + "</div></div>"
    )
    return library("Library, 3 clips selected", tool=tool, grid=grid_with(states, selecting=True), mode="Select", selecting=True)


def library_search() -> str:
    found = [
        ("Today", [clip("Ceiling shot", "Rocket League", "19:58", "0:30", "17.6")]),
        ("Yesterday", [clip("Flip reset shot", "Rocket League", "18:26", "0:30", "17.9", favorite=True)]),
        (
            "Tue 1 Dec",
            [
                clip("Pinch shot from midfield", "Rocket League", "22:14", "0:15", "9.1"),
                clip("No-scope shot", "Counter-Strike 2", "20:40", "0:30", "18.3"),
            ],
        ),
    ]
    sort_menu = menu(
        [("Newest", "", "checked"), ("Oldest", "", "active"), ("Largest", "", ""), ("Smallest", "", "")],
        "mock-menu mock-menu--sort",
        "Sort",
    )
    return library("Library, search and sort", tool=toolbar("shot", "4/148"), grid=grid_with({}, days=found, query="shot"), extra=sort_menu)


def library_empty() -> str:
    body = (
        topbar("library", "off")
        + '<main class="screen"><div class="library-body">'
        + sidebar_library(cap=False, games=[], total=0)
        + '<section class="library-main" aria-label="Clips"><div class="empty">'
        '<span class="keycap keycap--hero">F8</span>'
        f'<p class="empty-line">No clips yet{help_tip("No clips yet", "Press F8 in a game to save the last 30 s here.")}</p>'
        + button("Test F8")
        + "</div></section></div>"
        + statusbar("Library", FOLDER_LINK)
        + "</main>"
    )
    return page("Library, empty", body)


def library_error() -> str:
    bar = infobar(
        "error",
        "Encoder stopped",
        tip="fn8 cannot save clips now, but your saved clips are safe.",
        actions=button("Retry", cls="btn--primary") + button("Details"),
    )
    return library("Library, encoder error", state="error", bar=bar)


def library_save_failed() -> str:
    bar = infobar(
        "error",
        "Save failed",
        "Disk full · D:\\Clips\\Valorant",
        "fn8 cannot write to the clip folder, but the buffer is still on.",
        button("Change folder", cls="btn--primary"),
    )
    return library("Library, save failed", state="save-error", bar=bar)


def library_over() -> str:
    new_clip = clip(None, "Valorant", "21:52", "0:30", "20.6", over=True)
    days = [("Today", [new_clip] + DAYS[0][1])] + DAYS[1:]
    grid = grid_with({"Valorant 21:52": "is-new"}, days=days)
    bar = infobar(
        "warning",
        "Over 20 MB",
        "Valorant · 21:52 · 20.6 MB",
        "Discord rejects this clip, but Fit makes a smaller copy and keeps the original.",
        button("Fit", cls="btn--primary", attrs='aria-label="Fit 20 MB"'),
    )
    return library("Library, new clip over the limit", bar=bar, grid=grid)


# ---------------------------------------------------------------- editor

EDITOR_KEYS = [
    ("Space", "Play"),
    ("Left/Right", "1 s"),
    (",/.", "1 frame"),
    ("I/O", "Start/End"),
    ("S", "Split"),
    ("X", "Remove"),
    ("[/]", "Speed"),
    ("C", "Crop"),
    ("T", "Text"),
    ("Shift+1-3", "Mute track"),
    ("M", "Mute player"),
    ("Ctrl+Z", "Undo"),
    ("Ctrl+Y", "Redo"),
    ("1-4", "Target"),
    ("Ctrl+Enter", "Export"),
    ("Ctrl+S", "Save copy"),
    ("Ctrl+C", "Copy"),
    ("Esc", "Back"),
]

EDITOR_MENU = [("Favorite", "F", "active"), ("Rename", "F2", ""), ("Folder", "", ""), ("Reset edits", "", ""), None, ("Delete", "Del", "")]

TIP_EXPORT = "Export encodes the selection again for the target and copies the new clip."
TIP_SAVE_COPY = "Save copy is instant and keeps the quality, but cuts on whole seconds (0:12 to 0:46, 26.7 MB)."
TIP_SAVE_COPY_PARTS = "Save copy is instant and keeps the quality, but each part starts on a whole second (29.8 MB)."
TIP_SAVE_COPY_OFF = "Move a handle first, because this is the whole clip."
TIP_SAVE_COPY_EDITS = "Speed, crop and text need Export, because Save copy does not encode the video."
TIP_OVER = "Discord rejects this file, so use Fit 20 MB or a selection of 28 s or less."
TIP_OVER_EDITS = "Slow motion makes the clip longer, so use Fit 50 MB or remove 5.3 s."
TIP_EXPORT_FAILED = "The encoder returned an error, and the original clip did not change."
TIP_TRACKS = "Each lane shows one sound track, with its volume and its peak level in dB."
TIP_MIX = "This clip has only the mixed sound, because an older fn8 version saved it."
TIP_SPEED = "The speed applies to the part at the playhead, and the sound keeps its pitch."
TIP_CROP = "9:16 is the vertical format for TikTok and Shorts, and a drag moves the frame."

SPEEDS = ["0.5x", "1x", "2x", "4x"]


def target(key: int, name: str, size: str = "", limit: str = "", over: bool = False, selected: bool = False) -> str:
    return (
        f'<label class="target{" is-selected" if selected else ""}"><span class="hint">{key}</span>'
        f'<input class="visually-hidden" type="radio" name="target"{" checked" if selected else ""}><span class="radio-mark"></span>'
        f'<span class="target-name">{name}</span>{badge(size, limit, over) if size else ""}</label>'
    )


# ---- Sound lanes. The levels are synthetic: build.py reads no sound file.

TRACK_NAMES = {"game": "Game", "discord": "Discord", "mic": "Mic", "mix": "Mix"}
WAVE_COLUMNS = 240  # the product draws one column for each 3 px of the lane
WAVE_FLOOR = -48.0  # dB. A level at the floor or below has no height.
SILENCE = -120.0

# The moments of a 60 s clip, as parts of its length: (center, width, strength) of each fight in the
# game, and (start, end, average level in dB) of each time that a person speaks.
GAME_FIGHTS = [(0.27, 0.06, 0.8), (0.50, 0.065, 0.9), (0.635, 0.04, 1.15), (0.87, 0.05, 0.45)]
SPEECH = {
    "discord": [(0.05, 0.09, -20), (0.15, 0.17, -24), (0.30, 0.36, -17), (0.41, 0.435, -22), (0.65, 0.725, -13), (0.78, 0.82, -19), (0.92, 0.95, -22)],
    "mic": [(0.275, 0.29, -22), (0.625, 0.675, -11), (0.69, 0.71, -16), (0.83, 0.85, -24)],
}


def track_levels(kind: str) -> list[tuple[float, float]]:
    """The peak level and the average level (RMS) in dB for each column of a lane. The same on each run."""
    if kind == "mix":
        parts = [track_levels(name) for name in ("game", "discord", "mic")]
        return [
            (max(peak for peak, _ in column), 10 * math.log10(sum(10 ** (rms / 10) for _, rms in column)))
            for column in zip(*parts)
        ]
    noise = random.Random(f"fn8 {kind}")
    levels = []
    for index in range(WAVE_COLUMNS):
        at = (index + 0.5) / WAVE_COLUMNS
        if kind == "game":
            fight = max(strength * math.exp(-(((at - center) / width) ** 2)) for center, width, strength in GAME_FIGHTS)
            rms = -40 + 23 * fight + 2 * math.sin(index * 0.35) + noise.uniform(-2, 2)
            peak = rms + noise.uniform(4, 7) + (6 if noise.random() < 0.14 else 0)  # some shots are louder
        else:
            level = next((level for start, end, level in SPEECH[kind] if start <= at < end), None)
            if level is None or noise.random() < 0.16:  # no speech, or a pause between 2 words
                levels.append((SILENCE, SILENCE))
                continue
            rms = level - noise.uniform(0, 9)
            peak = rms + noise.uniform(5, 9)
        levels.append((min(peak, -1.0), rms))
    return levels


def wave_path(levels: list[float]) -> str:
    """A shape of steps around the center line of a 100 unit high box. Straight lines only."""

    def number(value: float) -> str:
        return f"{round(value, 1):g}"

    halves = [max(0.0, min(1.0, (level - WAVE_FLOOR) / -WAVE_FLOOR)) * 48 for level in levels]
    steps = ["M0 50"]
    for index, half in enumerate(halves):
        steps.append(f"V{number(50 - half)}H{index + 1}")
    steps.append("V50")
    for index in range(len(halves) - 1, -1, -1):
        steps.append(f"V{number(50 + halves[index])}H{index}")
    return "".join(steps) + "Z"


def volume_slider(name: str, gain: int) -> str:
    """The volume of one track: -24 to +12 dB, with a mark at 0 dB."""
    percent = f"{(gain + 24) / 36 * 100:.3f}%"
    return (
        f'<div class="slider slider--lane" role="slider" tabindex="0" aria-label="{name} volume" aria-valuemin="-24" aria-valuemax="12" '
        f'aria-valuenow="{gain}" aria-valuetext="{gain:+d} dB"><div class="slider-track"></div><div class="slider-zero" style="left: 66.667%"></div>'
        f'<div class="slider-fill" style="width: {percent}"></div><div class="slider-thumb" style="left: {percent}"></div></div>'
    )


def lane(kind: str, number: int, kept: list[tuple[float, float]], seconds: float, gain: int = 0, muted: bool = False) -> str:
    """One sound lane. `kept` gives the parts that the export keeps: the peak readout is their highest level."""
    name = TRACK_NAMES[kind]
    levels = [(peak + gain, rms + gain) for peak, rms in track_levels(kind)]
    in_kept = [
        peak
        for index, (peak, _) in enumerate(levels)
        if any(start <= (index + 0.5) / WAVE_COLUMNS * seconds < end for start, end in kept)
    ]
    peak = max(in_kept)
    peak_title = "Peak level of the kept parts" + (". Over 0 dB: the export limits it." if peak > 0 else "")
    peak_html = "" if muted else f'<span class="lane-peak{" is-over" if peak > 0 else ""}" title="{peak_title}" data-content>{peak:+.1f} dB</span>'
    mute = (
        f'<button class="lane-mute" type="button" aria-pressed="{"true" if muted else "false"}" aria-label="Mute {name}" '
        f'title="Mute {name} (Shift+{number})">{ico("mute" if muted else "volume")}</button>'
    )
    return (
        f'<div class="tl-row lane" role="group" aria-label="{name} track">'
        f'<div class="tl-head lane-head"><div class="lane-row"><span class="lane-name">{name}</span>{peak_html}{mute}</div>'
        f'<div class="lane-row">{volume_slider(name, gain)}{data(f"{gain:+d} dB", "lane-gain")}</div></div>'
        f'<div class="tl-body lane-wave"><svg class="wave" viewBox="0 0 {WAVE_COLUMNS} 100" preserveAspectRatio="none" role="img" aria-label="{name} waveform">'
        f'<path class="wave-peak" d="{wave_path([peak for peak, _ in levels])}"/>'
        f'<path class="wave-rms" d="{wave_path([rms for _, rms in levels])}"/></svg></div></div>'
    )


# (track, volume in dB, muted)
TRACKS = [("game", 0, False), ("discord", 0, False), ("mic", 0, False)]


def clock(value: float) -> str:
    return f"{int(value // 60)}:{value % 60:04.1f}"


def timeline(
    seconds: int,
    scene: str,
    start: float,
    end: float,
    playhead: float,
    tracks: list[tuple[str, int, bool]] | None = None,
    splits: tuple[float, ...] = (),
    removed: tuple[tuple[float, float], ...] = (),
    speeds: tuple[tuple[float, float, str], ...] = (),
    texts: tuple[tuple[float, float, str, bool], ...] = (),
    ghosts: tuple[tuple[float, float], ...] = (),
    locked: bool = False,
) -> str:
    """The ruler, the text lane, the video and the sound lanes, with the marks of the edits.

    `splits` are the borders between parts. `removed` are the parts that the export drops. `speeds` are parts with
    a speed other than 1x: (start, end, speed). `texts` are text items: (start, end, text, selected). `ghosts` are
    the whole-second ranges that Save copy uses.
    """

    def percent(value: float) -> str:
        return f"{value / seconds * 100:.3f}%"

    def span(first: float, last: float) -> str:
        return f"left: {percent(first)}; width: {percent(last - first)}"

    tracks = TRACKS if tracks is None else tracks
    borders = [start, *(time for part in sorted(removed) for time in part), end]
    kept = list(zip(borders[0::2], borders[1::2]))
    dropped = [(0, start), *removed, (end, seconds)]

    labels = "".join(f'<span style="left: {percent(tick)}" data-content>{tick // 60}:{tick % 60:02d}</span>' for tick in range(0, seconds, 10))
    frames = f'<div class="frame"><div class="footage footage--{scene}"></div></div>' * 12
    tip = TIP_MIX if tracks[0][0] == "mix" else TIP_TRACKS
    rows = f'<div class="tl-row tl-row--ruler"><div class="tl-head"><span class="label">Tracks</span>{help_tip("Tracks", tip)}</div><div class="tl-body ruler" aria-hidden="true">{labels}</div></div>'
    if texts:
        bars = "".join(
            f'<button class="text-bar{" is-selected" if selected else ""}" type="button" style="{span(first, last)}" '
            f'title="{clock(first)} to {clock(last)}"{CURRENT if selected else ""}>{data(text)}</button>'
            for first, last, text, selected in texts
        )
        ranges = "".join(
            f'<span class="tl-head-data" title="Selected text: {clock(first)} to {clock(last)}" data-content>{clock(first)} · {last - first:.1f} s</span>'
            for first, last, _, selected in texts
            if selected
        )
        rows += f'<div class="tl-row tl-row--text"><div class="tl-head"><span class="label">Text</span>{ranges}</div><div class="tl-body">{bars}</div></div>'
    rows += f'<div class="tl-row tl-row--video"><div class="tl-head"><span class="label">Video</span></div><div class="tl-body filmstrip">{frames}</div></div>'
    rows += "".join(lane(kind, number, kept, seconds, gain, muted) for number, (kind, gain, muted) in enumerate(tracks, 1))

    marks = "".join(f'<div class="tl-drop" style="{span(first, last)}"></div>' for first, last in dropped if last > first)
    marks += "".join(f'<div class="kept" style="{span(first, last)}"></div>' for first, last in kept)
    marks += (
        f'<div class="selection" style="left: {percent(start)}; right: {percent(seconds - end)}">'
        f'<div class="handle handle--start" role="slider" tabindex="0" aria-label="Clip start" aria-valuemin="0" aria-valuemax="{seconds}" '
        f'aria-valuenow="{start:g}" aria-valuetext="{clock(start)}"></div>'
        f'<div class="handle handle--end" role="slider" tabindex="0" aria-label="Clip end" aria-valuemin="0" aria-valuemax="{seconds}" '
        f'aria-valuenow="{end:g}" aria-valuetext="{clock(end)}"></div>'
        f'{data(clock(start), "handle-label handle-label--start")}{data(clock(end), "handle-label handle-label--end")}</div>'
    )
    marks += "".join(f'<div class="split" style="left: {percent(time)}" title="Split at {clock(time)}"></div>' for time in splits)
    marks += "".join(
        f'<span class="cut-tag" style="left: {percent(first)}" title="Removed: {clock(first)} to {clock(last)}">{ico("cross")}{data(f"{last - first:.1f} s")}</span>'
        for first, last in removed
    )
    marks += "".join(
        f'<span class="speed" style="{span(first, last)}" title="{speed}: {last - first:.1f} s becomes {(last - first) / float(speed[:-1]):.1f} s" data-content>{speed}</span>'
        for first, last, speed in speeds
    )
    marks += "".join(f'<div class="ghost" style="{span(first, last)}" title="Save copy uses this range"></div>' for first, last in ghosts)
    marks += f'<div class="playhead" style="left: {percent(playhead)}"></div>'
    classes = "timeline" + (" timeline--text" if texts else "") + (" is-locked" if locked else "")
    return f'<div class="{classes}" style="--seconds: {seconds}">{rows}<div class="tl-over">{marks}</div></div>'


def tools(speed: str = "1x", crop: str = "Full", removed: bool = False, parts: bool = False, undo: bool = True, locked: bool = False) -> str:
    """The edit tools above the timeline.

    `speed` and `removed` give the state of the part at the playhead. `parts` says that the clip has a split:
    with 1 part, Remove is disabled. `undo` says that the clip has an edit.
    """

    def tool(label: str, key: str, title: str, on: bool = True) -> str:
        return button(label, key, attrs=f'title="{title} ({key})"' + ("" if on and not locked else " disabled"))

    return (
        f'<div class="tools{" is-locked" if locked else ""}" role="toolbar" aria-label="Edit">'
        + tool("Split", "S", "Split at the playhead")
        + (tool("Restore", "X", "Restore this part") if removed else tool("Remove", "X", "Remove this part", parts))
        + f'<div class="tool-group"><span class="label">Speed</span>{help_tip("Speed", TIP_SPEED)}{segmented(SPEEDS, speed, "Speed of this part")}{hint("[ ]")}</div>'
        + f'<div class="tool-group"><span class="label">Crop</span>{help_tip("Crop", TIP_CROP)}{segmented(["Full", "9:16"], crop, "Crop")}{hint("C")}</div>'
        + f'<div class="tool-group">{tool("Text", "T", "Add text at the playhead")}</div>'
        + f'<div class="tools-end">{button("Undo", "Ctrl+Z", attrs="" if undo and not locked else "disabled")}</div></div>'
    )


def crop_frame(position: float, output: str) -> str:
    """The 9:16 crop on a 16:9 picture. `position` is 0 (left) to 1 (right). `output` is the size of the export."""
    width = 81 / 256 * 100
    left = position * (100 - width)
    return (
        f'<div class="crop-shade" style="left: 0; width: {left:.3f}%"></div><div class="crop-shade" style="left: {left + width:.3f}%; right: 0"></div>'
        f'<div class="crop-frame" role="slider" tabindex="0" aria-label="Crop position" aria-valuemin="0" aria-valuemax="100" aria-valuenow="{position * 100:g}" '
        f'style="left: {left:.3f}%; width: {width:.3f}%">{data(output, "crop-format")}</div>'
    )


def video_text(text: str, left: float, top: float, pixels: int, state: str = "", size: str = "M") -> str:
    """A text item on the picture. `state`: "", "is-selected" (with its controls) or "is-editing"."""
    controls = ""
    if state == "is-selected":
        controls = f'<div class="video-text-tools">{segmented(["S", "M", "L"], size, "Text size")}{icon_button("bin", "Remove text", "X")}</div>'
    return (
        f'<div class="video-text{" " + state if state else ""}" style="left: {left:g}%; top: {top:g}%; font-size: {pixels}px">'
        f"{data(text)}{controls}</div>"
    )


def size_meter(size: str, limit: str, fill: float, format_line: str, over_by: str = "", over_from: float | None = None, over_tip: str = TIP_OVER) -> str:
    """The predicted size. Over the limit: a cross, a hatch after the limit, and the amount over the limit."""
    over = over_from is not None
    over_html = f'<div class="size-meter-over" style="left: {over_from}%"></div>' if over else ""
    over_text = f'{data(over_by, "size-meter-over-by")}' if over else ""
    tip = help_tip("Over the limit", over_tip, "help--end") if over else ""
    return (
        '<div class="size-meter" role="status"><span class="label">Predicted</span>'
        f'<div class="size-meter-figure">{data(size)}<small data-content>/{limit}</small>{mark("fail" if over else "ok")}</div>'
        f'<div class="size-meter-bar"><div class="size-meter-fill" style="width: {fill}%"></div>{over_html}'
        f'<div class="size-meter-limit" style="left: {over_from if over else 100}%"></div></div>'
        f'<div class="size-meter-format">{over_text}{data(format_line)}{tip}</div></div>'
    )


def export_actions(main: str, save_copy_tip: str = TIP_SAVE_COPY) -> str:
    """The 2 buttons of the panel. Save copy is disabled with a tooltip that says why."""
    save_copy_on = save_copy_tip in (TIP_SAVE_COPY, TIP_SAVE_COPY_PARTS)
    save = button("Save copy", "Ctrl+S", "btn--block", "" if save_copy_on else "disabled")
    return (
        '<div class="export-actions">'
        f'<div class="action-row">{main}{help_tip("Export", TIP_EXPORT, "help--end help--up")}</div>'
        f'<div class="action-row">{save}{help_tip("Save copy", save_copy_tip, "help--end help--up")}</div></div>'
    )


EXPORT_BUTTON = button("Export", "Ctrl+Enter", "btn--primary btn--large btn--block")


def editor(
    title: str,
    clip_title: str,
    meta: str,
    clip_badge: str,
    scene: str,
    time: str,
    length: str,
    length_title: str,
    file: str,
    line: str,
    panel: str,
    tool_row: str = "",
    stage: str = "",
    extra: str = "",
    queue: str = "",
    status_html: str = "",
    copy: str = "",
    more: str = "",
) -> str:
    """One editor screen. `length` is the length of the export. `stage` is what lies on the picture (crop, text).

    `queue`: the Queue button of the status bar. `status_html`: a recorder status other than the default.
    `copy`: the Copy button of the header in a state of section 16. `more`: the More button with its open menu.
    """
    header = (
        '<header class="editor-header">'
        f'<a class="icon-btn" href="library.html" aria-label="Library" title="Library (Esc)">{ico("back")}{hint("Esc")}</a>'
        f'<div class="editor-heading"><h1 class="editor-title" data-content>{clip_title}</h1><p class="editor-meta" data-content>{meta}</p></div>'
        f"{clip_badge}{copy or button('Copy', 'Ctrl+C')}{more or icon_button('more', 'More', attrs=OPENS_MENU)}"
        "</header>"
    )
    main = (
        '<section class="editor-main" aria-label="Player">'
        f'<div class="player"><div class="footage footage--{scene}">{stage}</div></div>'
        '<div class="transport">'
        + icon_button("play", "Play", "Space")
        + data(time, "transport-time")
        + f'<div class="transport-end"><span data-content title="{length_title}">{length}</span>'
        + icon_button("volume", "Mute", "M", "icon-btn--quiet")
        + slider(70, "Player volume", small=True)
        + f"</div></div>{tool_row or tools(undo=False)}{line}</section>"
    )
    body = (
        topbar("library", status_html=status_html)
        + f'<main class="screen"><div class="editor">{header}{main}<aside class="panel" aria-label="Export">{panel}</aside></div>{extra}'
        + statusbar("Editor", data(file, "path"), queue=queue)
        + "</main>"
    )
    return page(title, body)


MALENIA = dict(
    clip_title="Malenia, finally",
    meta="Elden Ring · Thu 3 Dec, 23:05 · 1:00 · 1600 x 900 · 60 fps",
    clip_badge=badge("47.1", "50 MB"),
    scene="eldenring footage--bars",
    file="Elden Ring 2026-12-03 23-05-41.mp4",
)

# The Malenia clip with the selection 0:12.0 to 0:46.0 and no other edit.
MALENIA_TRIM = dict(time="<b>0:23.4</b> / 1:00.0", length="34.0 s", length_title="Selection: 0:12.0 to 0:46.0", **MALENIA)


def malenia_targets(sizes: tuple[str, str, str] = ("26.7", "19.0", "26.7"), selected: int = 2, over: bool = False, disabled: bool = False) -> str:
    """The 4 targets of the Malenia clip (limit 50 MB). `sizes`: Original, Fit 20 MB, Fit 50 MB."""
    return (
        f'<div class="targets{" is-disabled" if disabled else ""}" role="radiogroup" aria-label="Export target">'
        + target(1, "Original", sizes[0], "50 MB", over=over, selected=selected == 1)
        + target(2, "Fit 20 MB", sizes[1], "20 MB", selected=selected == 2)
        + target(3, "Fit 50 MB", sizes[2], "50 MB", selected=selected == 3)
        + target(4, "Custom")
        + "</div>"
    )


def malenia_ready_panel(notice: str = "") -> str:
    return (
        '<h2 class="label">Export</h2>'
        + malenia_targets()
        + size_meter("19.0", "20 MB", 95, "1600 x 900 · 60 fps · 34.0 s")
        + notice
        + export_actions(EXPORT_BUTTON)
    )


def editor_ready() -> str:
    """The 3 sound lanes: Game, Discord at -6 dB, and a muted Mic."""
    line = timeline(60, "eldenring", 12, 46, 23.4, tracks=[("game", 0, False), ("discord", -6, False), ("mic", 0, True)])
    return editor("Editor", line=line, panel=malenia_ready_panel(), tool_row=tools(), **MALENIA_TRIM)


def editor_cuts() -> str:
    """Cuts: the playhead is on a new split, and the part before it is removed."""
    panel = (
        '<h2 class="label">Export</h2>'
        + malenia_targets(("29.8", "19.0", "29.8"), selected=1)
        + size_meter("29.8", "50 MB", 59.6, "1600 x 900 · 60 fps · 38.0 s")
        + export_actions(EXPORT_BUTTON, TIP_SAVE_COPY_PARTS)
    )
    return editor(
        "Editor, cuts",
        time="<b>0:26.0</b> / 1:00.0",
        length="38.0 s",
        length_title="Export: 38.0 s. Selection: 0:08.0 to 0:52.0. Removed: 6.0 s.",
        line=timeline(60, "eldenring", 8, 52, 26, splits=(20, 26), removed=((20, 26),)),
        panel=panel,
        tool_row=tools(parts=True),
        **MALENIA,
    )


def editor_speed() -> str:
    """Cuts with speed: one part at 2x, one removed part, one part at 0.5x. The playhead is in the slow part."""
    panel = (
        '<h2 class="label">Export</h2>'
        + malenia_targets(("32.2", "19.0", "32.2"))
        + size_meter("19.0", "20 MB", 95, "1280 x 720 · 60 fps · 41.0 s")
        + export_actions(EXPORT_BUTTON, TIP_SAVE_COPY_EDITS)
    )
    return editor(
        "Editor, cuts and speed",
        time="<b>0:37.2</b> / 1:00.0",
        length="41.0 s",
        length_title="Export: 41.0 s. Selection: 0:08.0 to 0:52.0. Removed: 6.0 s. Speed: 2 parts.",
        line=timeline(60, "eldenring", 8, 52, 37.2, splits=(14, 20, 26, 34, 40), removed=((20, 26),), speeds=((8, 14, "2x"), (34, 40, "0.5x"))),
        panel=panel,
        tool_row=tools(speed="0.5x", parts=True),
        **MALENIA,
    )


def editor_crop() -> str:
    """The 9:16 crop and one text item. The text item is selected."""
    panel = (
        '<h2 class="label">Export</h2>'
        + malenia_targets(("8.8", "8.8", "8.8"), selected=1)
        + size_meter("8.8", "50 MB", 17.6, "506 x 900 · 60 fps · 34.0 s")
        + export_actions(EXPORT_BUTTON, TIP_SAVE_COPY_EDITS)
    )
    return editor(
        "Editor, crop 9:16 and text",
        time="<b>0:38.0</b> / 1:00.0",
        length="34.0 s",
        length_title="Selection: 0:12.0 to 0:46.0",
        line=timeline(60, "eldenring", 12, 46, 38, texts=((36, 44, "FINALLY", True),)),
        panel=panel,
        tool_row=tools(crop="9:16"),
        stage=crop_frame(0.5, "506 x 900") + video_text("FINALLY", 50, 70, 26, "is-selected"),
        **MALENIA,
    )


def editor_mix() -> str:
    """A clip from before the separate tracks: one Mix lane."""
    panel = (
        '<h2 class="label">Export</h2>'
        '<div class="targets" role="radiogroup" aria-label="Export target">'
        + target(1, "Original", "18.8", "20 MB", selected=True)
        + target(2, "Fit 20 MB", "18.8", "20 MB")
        + target(3, "Fit 50 MB", "18.8", "50 MB")
        + target(4, "Custom")
        + "</div>"
        + size_meter("18.8", "20 MB", 94, "1600 x 900 · 60 fps · 30.0 s")
        + export_actions(button("Copy", "Ctrl+C", "btn--primary btn--large btn--block"), TIP_SAVE_COPY_OFF)
    )
    return editor(
        "Editor, old clip with one Mix lane",
        clip_title="Widow 4k",
        meta="Overwatch 2 · Wed 2 Dec, 22:10 · 0:30 · 1600 x 900 · 60 fps",
        clip_badge=badge("18.8", "20 MB"),
        scene="overwatch footage--hud",
        time="<b>0:11.3</b> / 0:30.0",
        length="30.0 s",
        length_title="Selection: 0:00.0 to 0:30.0",
        file="Overwatch 2 2026-12-02 22-10-17.mp4",
        line=timeline(30, "overwatch", 0, 30, 11.3, tracks=[("mix", 0, False)]),
        panel=panel,
    )


def editor_over() -> str:
    panel = (
        '<h2 class="label">Export</h2>'
        '<div class="targets" role="radiogroup" aria-label="Export target">'
        + target(1, "Original", "21.3", "20 MB", over=True, selected=True)
        + target(2, "Fit 20 MB", "19.0", "20 MB")
        + target(3, "Fit 50 MB", "21.3", "50 MB")
        + target(4, "Custom")
        + "</div>"
        + size_meter("21.3", "20 MB", 93.9, "1600 x 900 · 60 fps · 30.0 s", "+1.3 MB", 93.9)
        + export_actions(button("Copy", "Ctrl+C", "btn--primary btn--large btn--block"), TIP_SAVE_COPY_OFF)
    )
    return editor(
        "Editor, clip over the limit",
        clip_title="Ace on Mirage",
        meta="Counter-Strike 2 · Fri 4 Dec, 20:47 · 0:30 · 1600 x 900 · 60 fps",
        clip_badge=badge("21.3", "20 MB", over=True),
        scene="cs2 footage--hud",
        time="<b>0:21.7</b> / 0:30.0",
        length="30.0 s",
        length_title="Selection: 0:00.0 to 0:30.0",
        file="Counter-Strike 2 2026-12-04 20-47-33.mp4",
        line=timeline(30, "cs2", 0, 30, 21.7),
        panel=panel,
    )


def editor_edits_over() -> str:
    """Over the limit after an edit: a slow part makes the whole clip longer than the limit permits."""
    panel = (
        '<h2 class="label">Export</h2>'
        + malenia_targets(("54.2", "19.0", "47.5"), selected=1, over=True)
        + size_meter("54.2", "50 MB", 92.3, "1600 x 900 · 60 fps · 69.0 s", "+4.2 MB", 92.3, TIP_OVER_EDITS)
        + export_actions(EXPORT_BUTTON, TIP_SAVE_COPY_EDITS)
    )
    return editor(
        "Editor, over the limit after edits",
        time="<b>0:35.0</b> / 1:00.0",
        length="69.0 s",
        length_title="Export: 69.0 s. Selection: 0:00.0 to 1:00.0. Speed: 1 part.",
        line=timeline(60, "eldenring", 0, 60, 35, splits=(31, 40), speeds=((31, 40, "0.5x"),)),
        panel=panel,
        tool_row=tools(speed="0.5x", parts=True),
        **MALENIA,
    )


def editor_exporting() -> str:
    panel = (
        '<h2 class="label">Export</h2>'
        + malenia_targets(disabled=True)
        + '<div class="size-meter" role="status" aria-live="polite"><span class="label">Exporting</span>'
        f'<div class="size-meter-figure">{data("62%")}</div>'
        '<div class="progress" role="progressbar" aria-valuenow="62" aria-valuemin="0" aria-valuemax="100" aria-label="Export progress">'
        '<div class="progress-fill" style="width: 62%"></div></div>'
        f'<div class="size-meter-format">{data("21.1/34.0 s · 1600 x 900 · 60 fps")}</div></div>'
        f'<div class="export-actions">{button("Cancel", cls="btn--large btn--block")}</div>'
    )
    return editor(
        "Editor, export in progress",
        line=timeline(60, "eldenring", 12, 46, 23.4, locked=True),
        panel=panel,
        tool_row=tools(locked=True),
        **MALENIA_TRIM,
    )


def editor_failed() -> str:
    notice = infobar("error", "Export failed", tip=TIP_EXPORT_FAILED, actions=button("Retry"), tip_cls="help--end")
    return editor("Editor, export failed", line=timeline(60, "eldenring", 12, 46, 23.4), panel=malenia_ready_panel(notice), tool_row=tools(), **MALENIA_TRIM)


def editor_done() -> str:
    panel = (
        '<h2 class="label">Export</h2>'
        f'<div class="result" role="status"><p class="result-title">{mark("ok")}Copied'
        f'{help_tip("Copied", "The new clip is on the clipboard and in the library, under Today.", "help--end")}</p>'
        f'<div class="result-row">{badge("18.7", "20 MB")}<span class="snackbar-keys">{kbd("Ctrl", "V")}</span></div>'
        f'{data("Elden Ring 2026-12-03 23-05-41 (20 MB).mp4", "path")}'
        f'<div class="result-row">{button("Copy again", cls="is-focus")}{button("Folder")}</div></div>'
        f'<div class="export-actions">{button("New export", cls="btn--block")}</div>'
    )
    return editor("Editor, export complete", line=timeline(60, "eldenring", 12, 46, 23.4), panel=panel, tool_row=tools(), **MALENIA_TRIM)


def editor_keys() -> str:
    """The editor with the list that the Keys button opens."""
    return editor(
        "Editor, keys",
        line=timeline(60, "eldenring", 12, 46, 23.4),
        panel=malenia_ready_panel(),
        tool_row=tools(),
        extra=keys_list(EDITOR_KEYS),
        **MALENIA_TRIM,
    )


# ---------------------------------------------------------------- settings

SECTIONS = {
    "Clip": "settings.html",
    "Capture": "settings-capture.html",
    "Audio": "settings-audio.html",
    "Save": "settings-save.html",
    "Storage": "settings-storage.html",
    "Games": "settings-games.html",
    "App": "settings-app.html",
}

CONFIG_PATH = "%APPDATA%\\fn8\\config.toml"


def setting(name: str, tip: str, control: str, tip_open: bool = False) -> str:
    """One row: the name, the help glyph, the control."""
    return (
        f'<div class="setting"><div class="setting-name"><span>{name}</span>{help_tip(name, tip, is_open=tip_open)}</div>'
        f'<div class="setting-control">{control}</div></div>'
    )


def settings(
    current: str,
    rows: str,
    state: str = "buffering",
    fill: bool = False,
    extra: str = "",
    title: str = "",
    queue: str = "",
    status_html: str = "",
    top: str = "",
) -> str:
    """One settings section. `fill`: the section takes the height of the pane, so that a list in it scrolls and the page does not.

    `queue`: the Queue button of the status bar. `status_html`: a recorder status other than the default.
    `top`: a top bar other than that of version 2 (section 17).
    """
    items = "".join(
        f'<li><a class="nav-item" href="{href}"{CURRENT if name == current else ""}><span>{name}</span></a></li>' for name, href in SECTIONS.items()
    )
    side = f'<aside class="sidebar" aria-label="Sections"><nav class="sidebar-section"><span class="label">Settings</span><ul>{items}</ul></nav></aside>'
    pane = (
        f'<div class="settings-pane{" settings-pane--fill" if fill else ""}"><section class="settings-group{" settings-group--fill" if fill else ""}" aria-label="{current}">'
        f'<h2 class="day-header"><span class="label">{current}</span></h2>{rows}</section></div>'
    )
    body = (
        (top or topbar("settings", state, status_html))
        + f'<main class="screen"><div class="settings-body">{side}{pane}</div>{extra}'
        + statusbar("Settings", data("fn8 0.1.0"), queue=queue)
        + "</main>"
    )
    return page(title or f"Settings, {current}", body)


def settings_clip() -> str:
    return settings(
        "Clip",
        setting("Length", "fn8 keeps this much of the game in memory.", select("30 s", "Length"))
        + setting(
            "Limit",
            "Discord free is 20 MB and Nitro Basic is 50 MB, and each new clip fits this limit.",
            segmented(["20 MB", "50 MB", "Custom"], "20 MB", "Limit"),
            tip_open=True,
        )
        + setting("Output", "The picture that fits this length and limit, at video 4.94 Mbps and 20 MB of memory.", data("1600 x 900 · 60 fps"))
        + setting("Format", "H.264 plays in Discord on each device.", data("H.264"))
        + setting("Auto copy", "After each save, press Ctrl+V in Discord.", switch("Auto copy", True)),
    )


def settings_capture() -> str:
    return settings(
        "Capture",
        setting(
            "Source",
            "Window shows only the game, and fn8 uses the monitor if the window gives no frames for 3 s.",
            segmented(["Window", "Monitor"], "Window", "Source"),
        )
        + setting("Max FPS", "fn8 uses 30 fps when a long clip needs it to stay sharp.", select("60", "Max FPS"))
        + setting("Pointer", "Shows the mouse pointer in the clip.", switch("Pointer", True)),
    )


def settings_audio() -> str:
    return settings(
        "Audio",
        setting(
            "Source",
            "Game keeps music players and browsers out of the clip.",
            segmented(["Game", "System", "Off"], "Game", "Source"),
        )
        + setting("Discord voice", "Adds the voice chat of Discord to each clip.", switch("Discord voice", True))
        + setting("Microphone", "Adds the default microphone, which fn8 opens only while the buffer is on.", switch("Microphone", True))
        + setting("Loudness", "fn8 sets each saved clip to a common loudness.", switch("Loudness", True))
        + setting("Bitrate", "A higher value leaves less of the size limit for the picture.", select("128 kbps", "Bitrate")),
    )


def settings_save() -> str:
    return settings(
        "Save",
        setting("Key", "The game also receives this key.", '<span class="keycap" data-content>F8</span>' + button("Change") + button("Test"))
        + setting("Sound", "fn8 plays a short sound when the clip is on the disk.", switch("Sound", True))
        + setting("Volume", "The volume of the save sound and the error sound.", slider(60, "Volume") + data("60") + icon_button("play", "Play sound")),
    )


def settings_storage() -> str:
    return settings(
        "Storage",
        setting("Folder", "New clips go here, and fn8 does not move old clips.", data("C:\\Users\\Sam\\Videos\\fn8", "path") + button("Change") + button("Open"))
        + setting(
            "Cap",
            TIP_STORAGE_CAP,
            '<input class="input input--number" type="text" value="50" aria-label="Cap in GB"><span class="field-unit">GB</span>' + switch("Cap", True),
        ),
    )


# ---- Settings > Games: the index (WP-D8). Each game, program and folder below is invented: build.py reads no disk.

ADDED = "Added"  # the source of a row that comes from games.allow or games.deny

# Where a scan finds the games of each source. A row shows the folder as its title.
GAME_ROOTS = {
    "Steam": "D:\\SteamLibrary\\steamapps\\common\\",
    "Epic": "C:\\Program Files\\Epic Games\\",
    "Riot": "C:\\Riot Games\\",
    "Battle.net": "C:\\Program Files (x86)\\",
    "Ubisoft": "C:\\Program Files (x86)\\Ubisoft\\Ubisoft Game Launcher\\games\\",
    "EA": "C:\\Program Files\\EA Games\\",
    "GOG": "C:\\GOG Games\\",
    "Xbox": "C:\\XboxGames\\",
    "Folder": "D:\\Games\\",
}

TIP_AUTO_START = "The buffer starts when a game window has focus and stays on until the game closes."
TIP_NOW = "fn8 records this game now."
TIP_NOW_NONE = "fn8 records no game now, so use Add game if your game runs."
TIP_FOLDERS = "Folders with games that have no launcher: each folder inside is one game."
TIP_FOLDER_MISSING = "fn8 cannot open E:\\Itch, so its games are not in the index until the drive is back."
TIP_INDEX = "Games from your launchers, folders and programs: a game that is on starts the buffer in each window size."
TIP_INDEX_AUTO_OFF = "Auto start is off, so only an added program that is on starts the buffer."
TIP_NO_GAMES = "fn8 found no launcher game, so add a folder or a program, and a fullscreen program still starts the buffer."

GAMES_KEYS = [
    ("Tab", "Next"),
    ("Up/Down", "Move"),
    ("Space", "On/Off"),
    ("Del", "Remove"),
    ("A", "Add game"),
    ("/", "Search"),
    ("Ctrl+Z", "Undo"),
    ("Ctrl+1", "Library"),
]


def game(name: str, source: str, where: str = "", on: bool = True) -> dict:
    """One row of the index. `where` is the folder of a game, or the entry of an added program."""
    return {"name": name, "source": source, "where": where or GAME_ROOTS[source] + name, "on": on}


def by_name(rows: list[dict]) -> list[dict]:
    return sorted(rows, key=lambda row: row["name"].lower())


# 8 games from 3 launchers, 2 games from the folder D:\Games, 1 added program.
GAMES_FEW = [
    game("Counter-Strike 2", "Steam"),
    game("Elden Ring", "Steam"),
    game("Hades II", "Steam"),
    game("Helldivers 2", "Steam"),
    game("Fortnite", "Epic"),
    game("Rocket League", "Epic"),
    game("League of Legends", "Riot"),
    game("Valorant", "Riot"),
    game("Celeste", "Folder"),
    game("Hollow Knight", "Folder"),
    game("osu!.exe", ADDED, "osu!.exe"),
]

# The games of a second folder, E:\Itch.
GAMES_ITCH = [game(name, "Folder", f"E:\\Itch\\{name}") for name in ("A Short Hike", "Among Us", "Baba Is You")]

# 44 rows: each source of the scan, and 2 added programs.
GAMES_MANY = (
    [
        game(name, "Steam")
        for name in (
            "Apex Legends",
            "Baldur's Gate 3",
            "Counter-Strike 2",
            "Cyberpunk 2077",
            "Dark Souls III",
            "Dead by Daylight",
            "Deep Rock Galactic",
            "Dota 2",
            "Elden Ring",
            "Hades II",
            "Helldivers 2",
            "Lethal Company",
            "Monster Hunter Wilds",
            "PUBG",
            "Rust",
            "Sea of Thieves",
            "Stardew Valley",
            "Team Fortress 2",
            "Terraria",
            "The Witcher 3",
        )
    ]
    + [game(name, "Epic") for name in ("Alan Wake 2", "Fall Guys", "Fortnite", "Rocket League")]
    + [game(name, "Riot") for name in ("League of Legends", "Valorant")]
    + [game(name, "Battle.net") for name in ("Diablo IV", "Hearthstone", "Overwatch 2", "World of Warcraft")]
    + [game(name, "Ubisoft") for name in ("Assassin's Creed Mirage", "Rainbow Six Siege")]
    + [game(name, "EA") for name in ("Battlefield 2042", "It Takes Two")]
    + [game(name, "GOG") for name in ("Disco Elysium", "Heroes of Might and Magic 3")]
    + [game(name, "Xbox") for name in ("Forza Horizon 5", "Halo Infinite", "Minecraft")]
    + [game(name, "Folder") for name in ("Celeste", "Factorio", "Hollow Knight")]
    + [game("osu!.exe", ADDED, "osu!.exe"), game("RobloxPlayerBeta.exe", ADDED, "RobloxPlayerBeta.exe")]
)

# Programs that have a window now and that fn8 does not record: (file name, its folder, full path).
PROGRAMS = [
    ("blender.exe", "Blender 4.2", "C:\\Program Files\\Blender Foundation\\Blender 4.2\\blender.exe"),
    ("Code.exe", "Microsoft VS Code", "C:\\Program Files\\Microsoft VS Code\\Code.exe"),
    ("PathOfExile.exe", "Path of Exile", "C:\\Program Files (x86)\\Grinding Gear Games\\Path of Exile\\PathOfExile.exe"),
]

SWITCH_CELLS = (
    '<span class="switch-cells" aria-hidden="true"><span class="switch-cell switch-cell--off">Off</span>'
    '<span class="switch-cell switch-cell--on">On</span></span>'
)


def game_row(row: dict, state: str = "", locked: bool = False, query: str = "", tab_stop: bool = False) -> str:
    """One game of the index: the name, the source, Remove (only for an added program) and the switch.

    `state`: "is-new" (added a moment ago) or "is-focus" (the keyboard focus is on the switch). `locked`: Auto
    start is off, so the switch of a game from the scan is disabled. `tab_stop`: the list is one Tab stop, and
    this row holds it. The switch has the state (aria-checked): the look of the row comes from it.
    """
    name, source = escape(row["name"]), row["source"]
    added = source == ADDED
    remove = icon_button("cross", f"Remove {name}", cls="icon-btn--quiet game-remove", attrs='tabindex="-1"') if added else '<span class="game-remove"></span>'
    tab = "" if tab_stop else ' tabindex="-1"'
    toggle = (
        f'<button class="game-toggle{" is-focus" if state == "is-focus" else ""}" type="button" role="switch" '
        f'aria-checked="{"true" if row["on"] else "false"}" aria-label="Record {name}"{tab}{" disabled" if locked and not added else ""}>{SWITCH_CELLS}</button>'
    )
    return (
        f'<li class="game{" is-new" if state == "is-new" else ""}" aria-label="{name}, {source}" title="{escape(row["where"])}">'
        f'<span class="game-name" data-content>{marked(row["name"], query)}</span><span class="game-source">{source}</span>{remove}{toggle}</li>'
    )


def game_list(rows: list[dict], states: dict[str, str], locked: bool = False, query: str = "") -> str:
    """The index. It scrolls, and it is one Tab stop: the row with the focus holds it, or the first row."""
    stop = next((row["name"] for row in rows if states.get(row["name"]) == "is-focus"), rows[0]["name"])
    items = "".join(game_row(row, states.get(row["name"], ""), locked, query, row["name"] == stop) for row in rows)
    return f'<ul class="game-list" aria-label="Index">{items}</ul>'


def program_menu(active: str) -> str:
    """The menu of Add game: each program that runs and that fn8 does not record, then the file picker."""
    rows = "".join(
        f'<div class="menu-item{" is-active" if exe == active else ""}" role="menuitem" tabindex="-1" title="{escape(path)}">'
        f'{data(exe)}<span class="hint" data-content>{folder}</span></div>'
        for exe, folder, path in PROGRAMS
    )
    return (
        f'<div class="menu" role="menu" aria-label="Add game">{rows}<div class="menu-separator" role="separator"></div>'
        '<div class="menu-item" role="menuitem" tabindex="-1"><span>Browse…</span></div></div>'
    )


def now_row(name: str) -> str:
    """The game that fn8 records now, with Ignore. With no game: None."""
    if not name:
        return setting("Now", TIP_NOW_NONE, ico("state-off") + "<span>None</span>")
    ignore = button("Ignore", attrs=f'aria-label="Ignore {name}" title="Ignore {name}: fn8 never records it"')
    return setting("Now", TIP_NOW, ico("state-buffering") + data(name) + ignore)


def folders_row(folders: list[tuple[str, bool]], tip: str = TIP_FOLDERS, tip_open: bool = False) -> str:
    """games.folders: one cell for each folder, then Add folder. `folders`: (path, the folder is missing)."""
    cells = ""
    for path, missing in folders:
        warning = f'<span class="mark mark--mid" role="img" aria-label="Missing">{ico("bang")}</span>' if missing else ""
        cells += (
            f'<span class="exe{" exe--missing" if missing else ""}" title="{path}{" is missing" if missing else ""}">{warning}'
            f'<span class="exe-path" data-content>{path}</span><button type="button" aria-label="Remove {path}">{ico("cross")}</button></span>'
        )
    return setting("Folders", tip, cells + button("Add folder", icon="plus"), tip_open)


def index_head(count: str, tip: str, tip_open: bool, off: int, query: str, add_menu: str) -> str:
    """The row above the index: the name, the count, Off only (if a row is off), Search, Add game."""
    off_only = f'<button class="btn" type="button" aria-pressed="false" aria-label="Off only" title="Off only">Off{data(str(off))}</button>' if off else ""
    search = (
        f'<label class="search{" is-focus" if query else ""}"><span class="kbd">/</span>'
        f'<input type="text" placeholder="Search" value="{escape(query)}" aria-label="Search games"></label>'
    )
    add = button(
        "Add game",
        "A",
        "is-press" if add_menu else "",
        f'{OPENS_MENU} aria-expanded="{"true" if add_menu else "false"}" title="Add a program as a game (A)"',
        "plus",
    )
    return (
        f'<div class="game-head"><div class="setting-name"><span>Index</span>{help_tip("Index", tip, is_open=tip_open)}{data(count, "game-count")}</div>'
        f'<div class="game-head-end">{off_only}{search}<span class="menu-anchor">{add}{add_menu}</span></div></div>'
    )


def games_view(
    rows: list[dict],
    title: str = "",
    now: str = "Valorant",
    auto: bool = True,
    folders: tuple[tuple[str, bool], ...] = (("D:\\Games", False),),
    count: str = "",
    states: dict[str, str] | None = None,
    query: str = "",
    folders_tip: str = "",
    index_tip: str = "",
    add_menu: str = "",
    extra: str = "",
) -> str:
    """The section Games. `now`: the game that fn8 records, or "". `folders_tip` and `index_tip` show that tooltip open."""
    rows = by_name(rows)
    off = sum(1 for row in rows if not row["on"])
    listing = (
        game_list(rows, states or {}, locked=not auto, query=query)
        if rows
        else f'<div class="game-empty">{mark("info")}<span>No games</span>{help_tip("No games", TIP_NO_GAMES)}</div>'
    )
    content = (
        setting("Auto start", TIP_AUTO_START, switch("Auto start", auto))
        + now_row(now)
        + folders_row(list(folders), folders_tip or TIP_FOLDERS, bool(folders_tip))
        + index_head(count or str(len(rows)), index_tip or TIP_INDEX, bool(index_tip), off, query, add_menu)
        + listing
    )
    return settings("Games", content, state="buffering" if now else "off", fill=True, extra=extra, title=title)


def settings_games() -> str:
    """8 games from 3 launchers, 1 folder with 2 games, 1 added program. fn8 records Valorant."""
    return games_view(GAMES_FEW)


def settings_games_many() -> str:
    """44 rows: the index scrolls, and the rows above it stay."""
    return games_view(GAMES_MANY, "Settings, Games, 44 games")


def settings_games_search() -> str:
    query = "ha"
    found = [row for row in GAMES_MANY if query in row["name"].lower()]
    return games_view(found, "Settings, Games, search", count=f"{len(found)}/{len(GAMES_MANY)}", query=query)


def settings_games_add() -> str:
    """The case "my game runs and fn8 does not record it", after click 1: the menu of Add game is open."""
    return games_view(GAMES_FEW, "Settings, Games, Add game", now="", add_menu=program_menu("PathOfExile.exe"))


def settings_games_added() -> str:
    """The same case after click 2: the program is a row of the index, and it is on."""
    rows = GAMES_FEW + [game(PROGRAMS[2][0], ADDED, PROGRAMS[2][2])]
    return games_view(rows, "Settings, Games, program added", now="", states={PROGRAMS[2][0]: "is-new"})


def settings_games_folder() -> str:
    """After Add folder: the second folder, its 3 games in the index, and the snackbar."""
    return games_view(
        GAMES_FEW + GAMES_ITCH,
        "Settings, Games, folder added",
        folders=(("D:\\Games", False), ("E:\\Itch", False)),
        states={row["name"]: "is-new" for row in GAMES_ITCH},
        extra=snackbar("check", "Folder added", actions=data("3 games")),
    )


def settings_games_off() -> str:
    """One game is off. Its switch turns it on again. The keyboard focus is on that switch."""
    rows = [{**row, "on": row["name"] != "Rocket League"} for row in GAMES_FEW]
    return games_view(rows, "Settings, Games, a game is off", states={"Rocket League": "is-focus"})


def settings_games_ignored() -> str:
    """After Ignore on a program that is not a game: fn8 records no game, and the program is a row that is off."""
    rows = GAMES_FEW + [game("ShareX.exe", ADDED, "C:\\Program Files\\ShareX\\ShareX.exe", on=False)]
    return games_view(
        rows,
        "Settings, Games, Ignore",
        now="",
        states={"ShareX.exe": "is-new"},
        extra=snackbar("", "Ignored", actions=data("ShareX.exe") + button("Undo", "Ctrl+Z")),
    )


def settings_games_missing() -> str:
    """A folder on a drive that is not connected: a warning mark in its cell, and the tooltip says what follows."""
    return games_view(
        GAMES_FEW,
        "Settings, Games, folder missing",
        folders=(("D:\\Games", False), ("E:\\Itch", True)),
        folders_tip=TIP_FOLDER_MISSING,
    )


def settings_games_empty() -> str:
    """A PC with no launcher game, no folder and no added program."""
    return games_view([], "Settings, Games, no games", now="", folders=())


def settings_games_auto_off() -> str:
    """Auto start is off: the games from the scan are disabled, and an added program still starts the buffer."""
    return games_view(GAMES_FEW, "Settings, Games, Auto start off", now="", auto=False, index_tip=TIP_INDEX_AUTO_OFF)


def settings_games_keys() -> str:
    return games_view(GAMES_FEW, "Settings, Games, keys", extra=keys_list(GAMES_KEYS))


def settings_app() -> str:
    return settings(
        "App",
        setting("Startup", "fn8 starts in the tray with Windows and opens no window.", switch("Startup", False))
        + setting("Theme", "Dark is black and light is white.", select("Dark", "Theme"))
        + setting("Config", "A change applies at once, and fn8 keeps the comments in the file.", data(CONFIG_PATH, "path") + button("Open")),
    )


# ---------------------------------------------------------------- resolution, Advanced, GPU, export queue (WP-D10)

# Each graphics card, clip and number below is invented: build.py reads no hardware and no file.
# The PC of these mockups has a screen of 2560 x 1440.

# The styles of this section are at the end of components.css (tokens only, no radius).

RESOLUTIONS = ["Auto", "720p", "1080p", "1440p", "4K"]
LIMITS = ["20 MB", "50 MB", "Custom"]
LIMITS_ADVANCED = ["20 MB", "50 MB", "100 MB", "500 MB", "1 GB", "Custom"]
SIZE_MODES = ["Limit", "Bitrate", "Quality"]
ENCODER_SPEEDS = ["Fast", "Balanced", "Slow"]
FRAME_RATES = ["30", "60", "120", "144", "240"]
PROFILES = [
    ("Fluid", "AV1 at 60 fps, and long clips get a smaller picture."),
    ("Sharp", "AV1 with the largest picture, and long clips drop to 30 fps."),
    ("Classic", "H.264 plays on every phone and PC."),
]

TIP_LENGTH = "fn8 keeps this much of the game in memory."
TIP_LIMIT = "Discord free is 20 MB and Nitro Basic is 50 MB, and each new clip fits this limit."
TIP_LIMIT_ADVANCED = "Each new clip fits this limit, but fn8 uses no more than 0.2 bits per pixel."
TIP_NO_LIMIT = "Size is {mode}, so a clip has no size limit and can be too large for Discord."
TIP_RESOLUTION = "Auto picks the largest picture that stays sharp, and a fixed size always has {fps} fps."
TIP_OUTPUT_SMALLER = "The game picture is 1920 x 1080, and fn8 never makes a picture larger."
TIP_LOW_FIXED = "1440p needs 31 MB for 30 s, so use Auto or a higher limit."
TIP_PROFILE = "How fn8 encodes each clip, now at video {mbps} Mbps and {memory} MB of memory."
TIP_NO_AV1 = "This graphics card has no AV1 encoder, so fn8 uses H.264."
TIP_AUTO_COPY = "After each save, press Ctrl+V in Discord."
TIP_ADVANCED = "Advanced adds larger limits, bitrate and quality modes, the encoder speed and the GPU choice."
TIP_SIZE = "Limit fits each clip to a size, Bitrate sets the video bitrate, and Quality keeps one picture quality."
TIP_SIZE_BITRATE = "Each clip of 30 s is 75.5 MB at this bitrate, and fn8 keeps that much in memory."
TIP_SIZE_QUALITY = "100 is the best picture, and the size of a clip depends on the game."
TIP_FLOOR = "The lowest quality in bits per pixel before fn8 uses a smaller picture or 30 fps."
TIP_FLOOR_OFF = "Quality has no bitrate, so the floor does not apply."
TIP_MAX_FPS = "The highest frame rate of a clip, and a higher rate needs more bits for the same picture."
TIP_AUDIO_BITRATE = "A higher value leaves less of the size limit for the picture."
TIP_ENCODER_SPEED = "Fast uses the least of the graphics card, and Slow gives the best picture for each bit."
TIP_GPU = "Auto uses the graphics card that shows the game, so no frame moves between cards."
TIP_ENCODER = "The encoder that the recorder uses now."
TIP_NO_ENCODER = "This graphics card has no video encoder, so select a different GPU."
TIP_SMOOTH = "Smooth blends extra frames for fluid motion, and the export takes longer."
TIP_EXPORT_QUEUE = "Export adds the clip to the queue, and the last export copies the new clip."
TIP_OPEN_BITRATE = "A bitrate sets no size limit, so compare the size with the limit of Discord."
TIP_OPEN_QUALITY = "Quality sets no size limit, and the size depends on the picture."
TIP_WAIT = "The queue waits while a game records, so an export never lowers the FPS."
TIP_WAITING = "The queue starts again when the game closes."

# The graphics cards of the GPU menu: (the DXGI description, the encoders that the card has).
ADAPTERS = [
    ("NVIDIA GeForce RTX 4070", "AV1 · H.264"),
    ("AMD Radeon RX 7800 XT", "AV1 · H.264"),
    ("AMD Radeon RX 6600", "H.264"),
    ("Intel UHD Graphics 770", "None"),
]


def recorder_status(text: str, error: bool = False) -> str:
    """The recorder status of the top bar, with data that STATUS does not have."""
    if error:
        return f'<div class="status status--error" role="status" aria-label="Error: {text}" title="Error: {text}">{ico("state-error")}{data(text)}</div>'
    full = "Buffering: " + text.replace(" · ", ", ")
    return f'<div class="status" role="status" aria-label="{full}" title="{full}">{ico("state-buffering")}{data(text)}</div>'


def clip_row(name: str, tip: str, control: str, tip_cls: str = "", tip_open: bool = False) -> str:
    """A settings row as setting(), with a class for the tooltip (help--up near the bottom of the pane)."""
    return (
        f'<div class="setting"><div class="setting-name"><span>{name}</span>{help_tip(name, tip, tip_cls, tip_open)}</div>'
        f'<div class="setting-control">{control}</div></div>'
    )


def number_field(value: str, unit: str, aria: str, wide: bool = False) -> str:
    return f'<input class="input input--number{" input--wide" if wide else ""}" type="text" value="{value}" aria-label="{aria}"><span class="field-unit">{unit}</span>'


def segmented_off(options: list[str], selected: str, aria: str) -> str:
    """Segments that do not apply now: disabled. The bold cell still gives the value."""
    cells = "".join(
        f'<button class="segment" type="button" role="radio" aria-checked="{"true" if option == selected else "false"}" disabled>{option}</button>'
        for option in options
    )
    return f'<div class="segmented" role="radiogroup" aria-label="{aria}" aria-disabled="true">{cells}</div>'


def profile_control(selected: str, no_av1: bool) -> str:
    """The 3 profiles, each with its help glyph. With no AV1 encoder: a warning mark before them."""
    cells = "".join(
        f'<span class="profile-option"><button class="segment" type="button" role="radio" aria-checked="{"true" if name == selected else "false"}">{name}</button>'
        f"{help_tip(name, tip)}</span>"
        for name, tip in PROFILES
    )
    warning = mark("warning") + data("No AV1") + help_tip("No AV1", TIP_NO_AV1) if no_av1 else ""
    return f'{warning}<div class="segmented profile-options" role="radiogroup" aria-label="Profile">{cells}</div>'


def clip_rows(
    limit: str = "20 MB",
    advanced: bool = False,
    custom: str = "",
    no_limit: str = "",
    no_limit_open: bool = False,
    resolution: str = "Auto",
    output: str = "1920 x 1080 · 60 fps",
    output_tip: str = "",
    output_open: bool = False,
    low_tip: str = "",
    no_av1: bool = False,
    mbps: str = "4.94",
    memory: str = "20",
    fps: str = "60",
    profile_tip: str = "",
) -> str:
    """The 5 rows of Settings > Clip.

    `advanced`: Limit has the large limits. `no_limit`: the size mode (Bitrate or Quality) that turns the limit off.
    `output_tip`: the game picture is smaller than the resolution. `low_tip`: the fixed size is under the quality floor.
    """
    if no_limit:
        limit_row = clip_row("Limit", TIP_NO_LIMIT.format(mode=no_limit), mark("info") + "<span>No limit</span>", tip_open=no_limit_open)
    else:
        field = number_field(custom, "MB", "Limit in MB") if limit == "Custom" else ""
        limit_row = clip_row("Limit", TIP_LIMIT_ADVANCED if advanced else TIP_LIMIT, segmented(LIMITS_ADVANCED if advanced else LIMITS, limit, "Limit") + field)
    shown = mark("info") + data(output) + help_tip("Output", output_tip, "help--end", output_open) if output_tip else data(output)
    shown = f'<span class="clip-output">{shown}</span>'
    low = infobar("warning", "Low quality", tip=low_tip, role="status").replace('class="help"', 'class="help is-open"') if low_tip else ""
    return (
        clip_row("Length", TIP_LENGTH, select("30 s", "Length"))
        + limit_row
        + clip_row("Resolution", TIP_RESOLUTION.format(fps=fps), segmented(RESOLUTIONS, resolution, "Resolution") + shown)
        + low
        + clip_row("Profile", profile_tip or TIP_PROFILE.format(mbps=mbps, memory=memory), profile_control("Fluid", no_av1))
        + clip_row("Auto copy", TIP_AUTO_COPY, switch("Auto copy", True))
    )


def advanced_head(on: bool, tip_open: bool = False) -> str:
    """The head of the group Advanced: the name, the help glyph, the line, and the switch at the right."""
    return (
        f'<h2 class="day-header day-header--switch"><span class="label">Advanced</span>{help_tip("Advanced", TIP_ADVANCED, is_open=tip_open)}'
        f'{switch("Advanced", on)}</h2>'
    )


def gpu_menu(selected: str, active: str) -> str:
    """The list of the GPU select: Auto, then each graphics card with its encoders. A card with no encoder is disabled."""

    def item(name: str, encoders: str) -> str:
        off = encoders == "None"
        state = ' aria-disabled="true"' if off else ""
        classes = "menu-item" + (" is-active" if name == active else "")
        end = f'<span class="hint"{" data-content" if not off else ""}>{encoders}</span>' if encoders else ""
        label = data(name) if name != "Auto" else "<span>Auto</span>"
        return f'<div class="{classes}" role="menuitemradio" tabindex="-1" aria-checked="{"true" if name == selected else "false"}"{state}>{label}{end}</div>'

    return f'<div class="menu" role="menu" aria-label="GPU">{item("Auto", "")}{"".join(item(name, encoders) for name, encoders in ADAPTERS)}</div>'


def gpu_control(value: str = "Auto", menu_active: str = "") -> str:
    """The GPU select. `menu_active`: the list is open, and this item has the keyboard focus."""
    label = "<span>Auto</span>" if value == "Auto" else data(value)
    opened = ' aria-expanded="true"' if menu_active else ""
    button_html = f'<button class="select" type="button" aria-haspopup="menu" aria-label="GPU"{opened}>{label}{ico("down")}</button>'
    return f'<span class="menu-anchor">{button_html}{gpu_menu(value, menu_active) if menu_active else ""}</span>'


def encoder_control(text: str, kind: str = "") -> str:
    """Status.encoder as data. `kind`: "" (works), "warning" (no AV1) or "fail" (no encoder)."""
    return (mark(kind) if kind else "") + data(text, "encoder-line" + (" is-error" if kind == "fail" else ""))


def advanced_rows(
    size: str = "Limit",
    bitrate: str = "20",
    quality: int = 80,
    size_open: bool = False,
    floor: str = "Auto",
    floor_value: str = "0.035",
    fps: str = "60",
    audio: str = "128 kbps",
    speed: str = "Balanced",
    gpu: str = "Auto",
    gpu_menu_active: str = "",
    encoder: str = "av1_nvenc 1920x1080 60 fps 4.94 Mbps",
    encoder_kind: str = "",
    encoder_open: bool = False,
) -> str:
    """The 7 rows of the group Advanced."""
    if size == "Bitrate":
        value, size_tip = number_field(bitrate, "Mbps", "Bitrate in Mbps"), TIP_SIZE_BITRATE
    elif size == "Quality":
        value, size_tip = slider(quality, "Quality") + data(str(quality)), TIP_SIZE_QUALITY
    else:
        value, size_tip = "", TIP_SIZE
    if size == "Quality":
        floor_row = clip_row("Floor", TIP_FLOOR_OFF, segmented_off(["Auto", "Custom"], floor, "Floor"))
    elif floor == "Custom":
        floor_row = clip_row("Floor", TIP_FLOOR, segmented(["Auto", "Custom"], floor, "Floor") + number_field(floor_value, "bpp", "Floor in bits per pixel", wide=True))
    else:
        floor_row = clip_row("Floor", TIP_FLOOR, segmented(["Auto", "Custom"], floor, "Floor") + data(f"{floor_value} bpp", "dim"))
    encoder_tip = {"": TIP_ENCODER, "warning": TIP_NO_AV1, "fail": TIP_NO_ENCODER}[encoder_kind]
    return (
        clip_row("Size", size_tip, segmented(SIZE_MODES, size, "Size") + value, tip_open=size_open)
        + floor_row
        + clip_row("Max FPS", TIP_MAX_FPS, segmented(FRAME_RATES, fps, "Max FPS"))
        + clip_row("Audio bitrate", TIP_AUDIO_BITRATE, select(audio, "Audio bitrate"))
        + clip_row("Speed", TIP_ENCODER_SPEED, segmented(ENCODER_SPEEDS, speed, "Speed"), "help--up")
        + clip_row("GPU", TIP_GPU, gpu_control(gpu, gpu_menu_active), "help--up")
        + clip_row("Encoder", encoder_tip, encoder_control(encoder, encoder_kind), "help--up", encoder_open)
    )


def queue_button(running: int = 0, queued: int = 0, percent: int = 0, done: int = 0, failed: int = 0, is_open: bool = False, waiting: bool = False) -> str:
    """The Queue button of the status bar: the count of the jobs that run or wait, and the progress of the job that runs.

    With no such job: the count of the failed jobs (inverse), or else of the done jobs.
    """
    todo = running + queued
    cls = ""
    if waiting:
        name, inner = f"{queued} queued, waiting for the game", data(str(queued), "queue-count") + ico("more")
    elif todo:
        name = f"{running} running, {queued} queued, {percent}%"
        inner = (
            data(str(todo), "queue-count")
            + f'<span class="queue-meter" aria-hidden="true"><span class="queue-meter-fill" style="width: {percent}%"></span></span>'
            + data(f"{percent}%")
        )
    elif failed:
        name, inner, cls = f"{failed} failed", ico("cross") + data(str(failed)), " btn--primary"
    elif done:
        name, inner = f"{done} done", ico("check") + data(str(done))
    else:
        name, inner = "no exports", ""
    return (
        f'<button class="btn queue-btn{cls}" type="button" aria-haspopup="dialog" aria-expanded="{"true" if is_open else "false"}" '
        f'aria-label="Queue: {name}" title="Queue (Q)">Queue{inner}{hint("Q")}</button>'
    )


# state: (icon, class of the mark, name of the mark, the state in the accessible name of the row)
JOB_STATES = {
    "running": ("play", "", "Running", "running"),
    "queued": ("more", " mark--wait", "Waiting", "queued"),
    "done": ("check", "", "OK", "done"),
    "failed": ("cross", " mark--inv", "Failed", "failed"),
    "cancelled": ("minus", "", "Cancelled", "cancelled"),
}


def badge_plain(size: str, edited: bool = False) -> str:
    """The size badge of a clip with no limit (Size is Bitrate or Quality): a frame and the size, no mark.

    `edited`: the file is the edited version of a clip (section 16).
    """
    edit = f'<span class="badge-edit">{ico("edit")}</span>' if edited else ""
    spoken = "Edited, size" if edited else "Size"
    return f'<span class="badge-size">{edit}<span class="badge-text" data-content><span class="visually-hidden">{spoken}: </span>{size}</span></span>'


def job(
    name: str,
    target_name: str,
    state: str,
    percent: int = 0,
    size: str = "",
    limit: str = "",
    error: str = "",
    error_tip: str = "",
    cls: str = "",
    kind: str = "",
) -> str:
    """One job of the export queue. `error`: the title of the error (1 to 3 words). `cls`: "is-focus" or "job--last".

    `kind` (section 16): "save" for a Save job (it makes the edited version of the clip), "new" for a Save as new job
    (it makes a separate clip, and its target has the tag New).
    """
    icon, mark_cls, word, spoken = JOB_STATES[state]
    mark_html = f'<span class="mark{mark_cls}" role="img" aria-label="{word}">{ico(icon)}</span>'
    action = {"": "", "save": "Save, ", "new": "Save as new, "}[kind]
    label = f"{name}, {action}{target_name}, {spoken}"
    name_html = data(name, "job-name")
    target_html = data(target_name, "job-target")
    if kind == "new":
        target_html = f'<span class="job-target">{data(target_name)}{kind_tag()}</span>'
    cancel = (
        f'<button class="icon-btn icon-btn--quiet job-cancel" type="button" aria-label="Cancel {escape(name)}" title="Cancel (Del)">{ico("cross")}</button>'
    )
    retry = button("Retry", attrs='title="Retry (R)"')
    if state == "running":
        label += f", {percent}%"
        end = (
            f'<div class="progress" role="progressbar" aria-label="Export progress" aria-valuenow="{percent}" aria-valuemin="0" aria-valuemax="100">'
            f'<div class="progress-fill" style="width: {percent}%"></div></div>{data(f"{percent}%", "job-percent")}{cancel}'
        )
    elif state == "queued":
        end = f'<span class="job-state">Queued</span>{cancel}'
    elif state == "done":
        name_html = f'<button class="job-name" type="button" title="Edit (Enter)" data-content>{escape(name)}</button>'
        size_badge = badge(size, limit, edited=kind == "save") if limit else badge_plain(size, kind == "save")
        end = size_badge + button("Copy", attrs='title="Copy (Ctrl+C)"') + button("Folder", attrs='title="Folder (O)"')
    elif state == "failed":
        end = f'<span class="job-error" title="{error_tip}">{error}</span>{retry}'
    else:
        end = f'<span class="job-state">Cancelled</span>{retry}'
    kind_attr = f' data-kind="{kind}"' if kind else ""
    return (
        f'<li class="job{" " + cls if cls else ""}" data-state="{state}"{kind_attr} aria-label="{escape(label)}">{mark_html}{name_html}'
        f'{target_html}<div class="job-end">{end}</div></li>'
    )


def queue_panel(jobs: list[str], finished: bool = True, wait: bool = False, bar: str = "") -> str:
    """The export queue: it opens above the status bar. `finished`: a job is done, failed or cancelled, so Clear is on.
    `wait`: the switch `Wait for game` is on."""
    listing = f'<ul class="job-list" aria-label="Exports">{"".join(jobs)}</ul>' if jobs else f'<div class="queue-empty">{mark("info")}<span>No exports</span></div>'
    clear = button("Clear", attrs='title="Remove the finished exports (Shift+Del)"' if finished else "disabled")
    head = f'<span class="label">Wait for game</span>{help_tip("Wait for game", TIP_WAIT, "help--end")}{switch("Wait for game", wait)}'
    return (
        '<section class="queue" role="dialog" aria-label="Queue">'
        f'<header class="queue-head"><h2 class="label">Queue</h2>{data(str(len(jobs)), "queue-total")}<div class="queue-head-end">{head}{clear}</div></header>'
        f"{bar}{listing}</section>"
    )


QUEUE_IDLE = queue_button()
STATUS_100 = "Valorant · 30 s · 100 MB"


def clip_view(title: str, rows: str, **more) -> str:
    """Settings > Clip with the styles and the Queue button of this section."""
    more.setdefault("queue", QUEUE_IDLE)
    return settings("Clip", rows, title=title, **more)


def settings_advanced_off() -> str:
    """Advanced is off: one new row (Resolution) and one switch. 1080p at 60 fps in 20 MB."""
    return clip_view("Settings, Clip, Advanced off", clip_rows(resolution="1080p") + advanced_head(False, tip_open=True))


def settings_resolution_smaller() -> str:
    """1440p on a game picture of 1920 x 1080: the output is 1920 x 1080, with a mark and a tooltip."""
    rows = clip_rows(resolution="1440p", output_tip=TIP_OUTPUT_SMALLER, output_open=True) + advanced_head(False)
    return clip_view("Settings, Clip, resolution above the game picture", rows)


def settings_resolution_low() -> str:
    """A fixed size under the quality floor: the warning info bar, with a symbol and no hue."""
    rows = clip_rows(resolution="1440p", output="2560 x 1440 · 60 fps", low_tip=TIP_LOW_FIXED) + advanced_head(False)
    return clip_view("Settings, Clip, fixed size under the quality floor", rows)


def settings_advanced() -> str:
    """Advanced is on: Limit has the large limits, and 7 rows show below the switch."""
    rows = (
        clip_rows(limit="100 MB", advanced=True, resolution="1440p", output="2560 x 1440 · 60 fps", mbps="25.21", memory="95")
        + advanced_head(True)
        + advanced_rows(encoder="av1_nvenc 2560x1440 60 fps 25.21 Mbps")
    )
    return clip_view("Settings, Clip, Advanced on", rows, status_html=recorder_status(STATUS_100))


def settings_advanced_bitrate() -> str:
    """Size is Bitrate: a bitrate field, and Limit shows No limit."""
    rows = (
        clip_rows(advanced=True, no_limit="Bitrate", output="2560 x 1440 · 60 fps", mbps="20.00", memory="76")
        + advanced_head(True)
        + advanced_rows(size="Bitrate", size_open=True, encoder="av1_nvenc 2560x1440 60 fps 20.00 Mbps")
    )
    return clip_view("Settings, Clip, Advanced, bitrate", rows, status_html=recorder_status("Valorant · 30 s · 20 Mbps"))


def settings_advanced_quality() -> str:
    """Size is Quality: a value of 1 to 100, Limit shows No limit with its tooltip, and Floor does not apply."""
    rows = (
        clip_rows(advanced=True, no_limit="Quality", no_limit_open=True, output="2560 x 1440 · 60 fps", profile_tip="How fn8 encodes each clip, now with 332 MB of memory at most.")
        + advanced_head(True)
        + advanced_rows(size="Quality", encoder="av1_nvenc 2560x1440 60 fps quality 80")
    )
    return clip_view("Settings, Clip, Advanced, quality", rows, status_html=recorder_status("Valorant · 30 s · Quality 80"))


def settings_advanced_gpu() -> str:
    """The GPU list is open: Auto, 3 graphics cards with their encoders, and 1 card with no encoder."""
    rows = (
        clip_rows(limit="Custom", custom="250", advanced=True, output="2560 x 1440 · 144 fps", mbps="63.14", memory="238", fps="144")
        + advanced_head(True)
        + advanced_rows(floor="Custom", floor_value="0.020", fps="144", audio="192 kbps", speed="Fast", gpu_menu_active="AMD Radeon RX 7800 XT", encoder="av1_nvenc 2560x1440 144 fps 63.14 Mbps")
    )
    return clip_view("Settings, Clip, Advanced, GPU list", rows, status_html=recorder_status("Valorant · 30 s · 250 MB"))


def settings_advanced_amd() -> str:
    """An AMD graphics card with AV1: the encoder status shows av1_amf."""
    rows = clip_rows(advanced=True) + advanced_head(True) + advanced_rows(gpu="AMD Radeon RX 7800 XT", encoder="av1_amf 1920x1080 60 fps 4.94 Mbps")
    return clip_view("Settings, Clip, Advanced, AMD graphics card", rows)


def settings_advanced_no_av1() -> str:
    """A graphics card with no AV1 encoder: a warning mark at Profile and at Encoder, and fn8 uses H.264."""
    rows = (
        clip_rows(advanced=True, output="1600 x 900 · 60 fps", no_av1=True)
        + advanced_head(True)
        + advanced_rows(floor_value="0.050", gpu="AMD Radeon RX 6600", encoder="h264_amf (no AV1) 1600x900 60 fps 4.94 Mbps", encoder_kind="warning", encoder_open=True)
    )
    return clip_view("Settings, Clip, Advanced, no AV1 encoder", rows)


def settings_advanced_no_encoder() -> str:
    """A graphics card with no video encoder: the recorder status is an error, and Encoder shows the error text."""
    error = "No video encoder on this GPU"
    rows = (
        clip_rows(advanced=True)
        + advanced_head(True)
        + advanced_rows(gpu="Intel UHD Graphics 770", encoder=error, encoder_kind="fail", encoder_open=True)
    )
    return clip_view("Settings, Clip, Advanced, no encoder", rows, state="error", status_html=recorder_status(error, error=True))


# ---- The export dialog with Advanced on. The clip has 2560 x 1440 and was saved with a limit of 100 MB.

CLUTCH = dict(
    clip_title="Clutch 1v3 on Ascent",
    meta="Valorant · Sun 6 Dec, 21:30 · 0:30 · 2560 x 1440 · 60 fps",
    clip_badge=badge("95.0", "100 MB"),
    scene="valorant footage--hud",
    file="Valorant 2026-12-06 21-30-33.mp4",
    time="<b>0:11.3</b> / 0:30.0",
    length="20.0 s",
    length_title="Selection: 0:04.0 to 0:24.0",
)


def custom_fields(mode: str, value: str, resolution: str, extra: str = "") -> str:
    """The fields of the Custom target with Advanced on: the size mode, its value, the resolution, the frame rate."""
    if mode == "Limit":
        field = number_field(value, "MB", "Limit in MB")
    elif mode == "Bitrate":
        field = number_field(value, "Mbps", "Bitrate in Mbps")
    else:
        field = slider(int(value), "Quality", small=True) + data(value)
    return (
        '<div class="custom-fields">'
        f'{segmented(SIZE_MODES, mode, "Size")}'
        f"<span>{mode}</span><div>{field}</div>"
        f'<span>Resolution</span><div>{select(resolution, "Resolution")}</div>'
        f'<span>FPS</span><div>{select("60", "FPS")}</div>{extra}</div>'
    )


def size_meter_open(size: str, format_line: str, tip: str) -> str:
    """The predicted size of a target with no limit: the size, No limit with a help glyph, the format."""
    return (
        '<div class="size-meter" role="status"><span class="label">Predicted</span>'
        f'<div class="size-meter-figure">{data(size)}<small data-content>MB</small></div>'
        f'<div class="size-meter-none">{mark("info")}<span>No limit</span>{help_tip("No limit", tip, "help--end")}</div>'
        f'<div class="size-meter-format">{data(format_line)}</div></div>'
    )


def smooth_row() -> str:
    return f'<div class="panel-row"><span class="label">Smooth</span>{help_tip("Smooth", TIP_SMOOTH, "help--end")}{switch("Smooth", False)}</div>'


def export_actions_queue(main: str) -> str:
    """The 2 buttons of the panel. Export adds a job to the queue. The clip has a selection, so Save copy is on."""
    return (
        '<div class="export-actions">'
        f'<div class="action-row">{main}{help_tip("Export", TIP_EXPORT_QUEUE, "help--end help--up")}</div>'
        f'<div class="action-row">{button("Save copy", "Ctrl+S", "btn--block")}{help_tip("Save copy", TIP_SAVE_COPY, "help--end help--up")}</div></div>'
    )


def advanced_export(title: str, custom_badge: str, fields: str, meter: str) -> str:
    """The export panel with Advanced on. Custom is selected, and its fields show."""
    custom = (
        '<label class="target is-selected"><span class="hint">4</span><input class="visually-hidden" type="radio" name="target" checked>'
        f'<span class="radio-mark"></span><span class="target-name">Custom</span>{custom_badge}</label>'
    )
    panel = (
        '<h2 class="label">Export</h2>'
        '<div class="targets" role="radiogroup" aria-label="Export target">'
        + target(1, "Original", "63.3", "100 MB")
        + target(2, "Fit 20 MB", "19.0", "20 MB")
        + target(3, "Fit 50 MB", "47.5", "50 MB")
        + custom
        + "</div>"
        + fields
        + smooth_row()
        + meter
        + export_actions_queue(EXPORT_BUTTON)
    )
    return editor(
        title,
        line=timeline(30, "valorant", 4, 24, 11.3),
        panel=panel,
        tool_row=tools(),
        queue=QUEUE_IDLE,
        status_html=recorder_status(STATUS_100),
        **CLUTCH,
    )


def editor_export_advanced() -> str:
    """Custom with a limit of 100 MB at 1080p: fn8 uses 0.2 bits per pixel at most, so the file is 62.5 MB."""
    return advanced_export(
        "Editor, export with Advanced on",
        badge("62.5", "100 MB"),
        custom_fields("Limit", "100", "1080p"),
        size_meter("62.5", "100 MB", 62.5, "1920 x 1080 · 60 fps · 20.0 s"),
    )


def editor_export_bitrate() -> str:
    """Custom with a bitrate: the size has no limit, so the badge has no mark and the meter has no bar."""
    return advanced_export(
        "Editor, export with a bitrate",
        badge_plain("50.3 MB"),
        custom_fields("Bitrate", "20", "1080p"),
        size_meter_open("50.3", "1920 x 1080 · 60 fps · 20.0 s", TIP_OPEN_BITRATE),
    )


def editor_export_quality() -> str:
    """Custom with a quality value: the predicted size is an estimate."""
    return advanced_export(
        "Editor, export with a quality value",
        badge_plain("~88 MB"),
        custom_fields("Quality", "80", "Auto"),
        size_meter_open("~88", "2560 x 1440 · 60 fps · 20.0 s", TIP_OPEN_QUALITY),
    )


def queued_panel(main: str) -> str:
    """The export panel of the Malenia clip, with Export as a job of the queue."""
    return '<h2 class="label">Export</h2>' + malenia_targets() + size_meter("19.0", "20 MB", 95, "1600 x 900 · 60 fps · 34.0 s") + export_actions_queue(main)


def editor_export_queued() -> str:
    """A moment after Export: the button shows Queued for 2 s, the editor is not locked, and the Queue button shows the progress."""
    main = f'<button class="btn btn--primary btn--large btn--block" type="button" aria-live="polite"><span class="btn-state">{ico("check")}Queued</span></button>'
    return editor(
        "Editor, export queued",
        line=timeline(60, "eldenring", 12, 46, 23.4),
        panel=queued_panel(main),
        tool_row=tools(),
        queue=queue_button(running=1, percent=12),
        **MALENIA_TRIM,
    )


def editor_export_done() -> str:
    """The job is done: the snackbar Copied, and the Queue button shows 1 done job."""
    done = snackbar("check", "Copied", kbd("Ctrl", "V"), badge("18.7", "20 MB") + button("Folder"))
    return editor(
        "Editor, export done",
        line=timeline(60, "eldenring", 12, 46, 23.4),
        panel=queued_panel(EXPORT_BUTTON),
        tool_row=tools(),
        extra=done,
        queue=queue_button(done=1),
        **MALENIA_TRIM,
    )


# ---- The export queue.

JOB_RUNNING = job("Malenia, finally", "Fit 20 MB", "running", percent=62)
JOBS_QUEUED = [job("Ace on Mirage", "Fit 20 MB", "queued"), job("Clutch 1v3 on Ascent", "Quality 80", "queued", cls="job--last")]
JOBS_DONE = [job("Ceiling shot", "Fit 20 MB", "done", size="16.9", limit="20 MB"), job("Widow 4k", "100 MB", "done", size="62.5", limit="100 MB")]


def export_queue() -> str:
    """1 job runs, 2 jobs wait, 2 jobs are done."""
    return library(
        "Export queue, running, queued and done",
        overlay=queue_panel([JOB_RUNNING] + JOBS_QUEUED + JOBS_DONE),
        queue=queue_button(running=1, queued=2, percent=62, is_open=True),
    )


def export_queue_running() -> str:
    """1 job runs. The queue is open in the editor: the tools and the timeline are not locked."""
    return editor(
        "Export queue, 1 running",
        line=timeline(60, "eldenring", 12, 46, 23.4),
        panel=queued_panel(EXPORT_BUTTON),
        tool_row=tools(),
        extra=queue_panel([job("Malenia, finally", "Fit 20 MB", "running", percent=12)], finished=False),
        queue=queue_button(running=1, percent=12, is_open=True),
        **MALENIA_TRIM,
    )


def export_queue_done() -> str:
    """Each job is done. The keyboard focus is on a job: Enter opens it in the editor."""
    jobs = [
        job("Clutch 1v3 on Ascent", "Quality 80", "done", size="212 MB", cls="is-focus"),
        job("Ace on Mirage", "Fit 20 MB", "done", size="19.0", limit="20 MB"),
        job("Malenia, finally", "Fit 20 MB", "done", size="18.7", limit="20 MB"),
    ] + JOBS_DONE
    return library("Export queue, done", overlay=queue_panel(jobs), queue=queue_button(done=5, is_open=True))


def export_queue_failed() -> str:
    """A job failed, and the user cancelled a job. Both have Retry. The Queue button is inverse."""
    jobs = [
        job("Ace on Mirage", "Fit 20 MB", "failed", error="Export failed", error_tip=TIP_EXPORT_FAILED),
        job("Clutch 1v3 on Ascent", "Quality 80", "cancelled"),
        job("Malenia, finally", "Fit 20 MB", "done", size="18.7", limit="20 MB"),
    ]
    return library("Export queue, failed and cancelled", overlay=queue_panel(jobs), queue=queue_button(failed=1, is_open=True))


def export_queue_empty() -> str:
    """No job. The queue is open in the settings."""
    rows = clip_rows(resolution="1080p") + advanced_head(False)
    return clip_view("Export queue, empty", rows, extra=queue_panel([], finished=False), queue=queue_button(is_open=True))


def export_queue_waiting() -> str:
    """Wait for game is on and a game records, so the 3 jobs wait. Run now starts them."""
    bar = infobar("info", "Waiting", "Valorant", TIP_WAITING, button("Run now"), role="status", tip_cls="help--end")
    jobs = [job("Malenia, finally", "Fit 20 MB", "queued")] + JOBS_QUEUED
    return library(
        "Export queue, waiting for the game",
        overlay=queue_panel(jobs, finished=False, wait=True, bar=bar),
        queue=queue_button(queued=3, is_open=True, waiting=True),
    )


# ---------------------------------------------------------------- clip versions (section 16)

# One clip has its original and at most one edited version. Save makes the edited version, Save as new
# makes a separate clip, and Original deletes the edited version. The edits stay with the clip.

# The new name of the target `Original`, because the word Original is now an action.
TARGET_SOURCE = "Source"

TIP_SAVE = "Save adds a job that makes the edited version of this clip, and the original stays."
TIP_SAVE_NONE = "This clip has no edit and fits the target, so there is nothing to save."
TIP_SAVED = "The edited version has each edit, so change an edit or the target to save again."
TIP_SAVE_JOB = "This Save is in the queue, and a later edit needs a new Save."
TIP_SAVE_AS_NEW = "Save as new adds a job that makes a separate clip, and this clip does not change."
TIP_ORIGINAL = "Original deletes the edited version, so the clip is the original of {size} MB again, and the edits stay."
TIP_ORIGINAL_OFF = "This clip is the original, because it has no edited version."
TIP_FITS = "This clip already fits 20 MB, so Copy is enough."
TITLE_QUICK_CUT = "Save as new with no encode: instant, same quality, cuts on whole seconds (0:12 to 0:46, 26.7 MB)."
TIP_QUICK_CUT_WHOLE = "Move a handle first, because this is the whole clip."

# What the Copy button of the editor header copies: (title, the pencil shows).
COPIES = {
    "original": ("Copy the original (Ctrl+C)", False),
    "edited": ("Copy the edited version (Ctrl+C)", True),
    "save": ("Save, then copy (Ctrl+C)", True),
}

VERSION_KEYS = [row for row in EDITOR_KEYS if row[1] not in ("Export", "Save copy", "Copy", "Back")] + [
    ("Ctrl+S", "Save"),
    ("Ctrl+Shift+S", "Save as new"),
    ("Ctrl+C", "Copy"),
    ("Q", "Queue"),
    ("Esc", "Back"),
]

# The More menu of the editor. Quick cut is a button of the export panel (the owner kept it: "keep").
VERSION_MENU = [
    ("Unfavorite", "F", ""),
    ("Rename", "F2", ""),
    ("Folder", "", ""),
    ("Reset edits", "", ""),
    None,
    ("Delete", "Del", ""),
]

# The menu of a card with an edited version: Save as new and Original show only on such a card.
CARD_MENU_EDITED = [
    ("Copy", "Ctrl+C", ""),
    ("Edit", "Enter", ""),
    ("Select", "Space", ""),
    ("Unfavorite", "F", ""),
    ("Rename", "F2", ""),
    ("Folder", "", ""),
    None,
    ("Save as new", "", ""),
    ("Original", "", "active"),
    None,
    ("Delete", "Del", ""),
]

# The cards of the library that show an edited version: the length and the size are those of the edited version.
EDITED_MALENIA = {"edited": True, "size": "18.7", "limit": "20 MB", "length": "0:34", "original": "47.1 MB"}
EDITED_CLUTCH = {"edited": True, "size": "12.4", "limit": "20 MB", "length": "0:20", "original": "18.4 MB"}
EDITED_CEILING = {"edited": True, "size": "16.9", "limit": "20 MB", "length": "0:24", "original": "17.6 MB"}

BADGE_ORIGINAL = badge("47.1", "50 MB")
BADGE_EDITED = badge("18.7", "20 MB", edited=True)


def kind_tag() -> str:
    """The tag of a job or a result of Save as new: a separate clip."""
    return '<span class="kind-tag">New</span>'


def save_button(state: str, percent: int = 0) -> str:
    """The main button of the export panel.

    `state`: "save" (edits that are not saved), "none" (nothing to save), "saved" (the edited version has each edit),
    "queued" or "running" (a Save job of these edits waits or runs, with `percent`).
    """
    if state in ("save", "none"):
        off = "" if state == "save" else " disabled"
        return (
            f'<button class="btn btn--primary btn--large btn--block save-btn" type="button" data-state="{state}"{off}>'
            f'<span>Save</span>{hint("Ctrl+S")}</button>'
        )
    if state == "saved":
        name, inner = "Saved", f'<span class="btn-state">{ico("check")}Saved</span>'
    elif state == "queued":
        name, inner = "Save: queued", f'<span class="btn-state">{ico("more")}Queued</span>'
    else:
        name = f"Save: running, {percent}%"
        inner = (
            f'<span class="btn-state">{ico("play")}{data(f"{percent}%")}</span>'
            f'<span class="queue-meter" aria-hidden="true"><span class="queue-meter-fill" style="width: {percent}%"></span></span>'
        )
    return (
        f'<button class="btn btn--large btn--block save-btn" type="button" data-state="{state}" aria-disabled="true" aria-live="polite" '
        f'aria-label="{name}">{inner}</button>'
    )


def version_actions(state: str, percent: int = 0, original: str = "", quick: bool = True, quick_open: bool = False) -> str:
    """The buttons of the export panel: Save, Save as new, then Original and Quick cut in one row.

    `original`: the size of the original in MB if the clip has an edited version. With no edited version, Original is off.
    `quick`: Quick cut can run (the edits are cuts only, and the selection is not the whole clip). `quick_open`: its tooltip shows.
    """
    tips = {"save": TIP_SAVE, "none": TIP_SAVE_NONE, "saved": TIP_SAVED, "queued": TIP_SAVE_JOB, "running": TIP_SAVE_JOB}
    new = button("Save as new", "Ctrl+Shift+S", "btn--block", "disabled" if state == "none" else "")
    back = button("Original", cls="btn--block original-btn", attrs="" if original else "disabled")
    back_tip = TIP_ORIGINAL.format(size=original) if original else TIP_ORIGINAL_OFF
    quick_cut = button("Quick cut", cls="btn--block", attrs="" if quick else "disabled")
    quick_tip = TITLE_QUICK_CUT if quick else TIP_QUICK_CUT_WHOLE
    return (
        '<div class="export-actions">'
        f'<div class="action-row">{save_button(state, percent)}{help_tip("Save", tips[state], "help--end help--up")}</div>'
        f'<div class="action-row">{new}{help_tip("Save as new", TIP_SAVE_AS_NEW, "help--end help--up")}</div>'
        f'<div class="action-row">{back}{help_tip("Original", back_tip, "help--center help--up")}'
        f'{quick_cut}{help_tip("Quick cut", quick_tip, "help--end help--up", is_open=quick_open)}</div></div>'
    )


def copy_button(copies: str, wait: str = "", percent: int = 0) -> str:
    """The Copy button of the editor header.

    `copies`: "original", "edited" (the edited version, at once) or "save" (a Save job first, then the copy).
    `wait`: "queued" or "running" while the copy waits for its Save job.
    """
    title, pencil = COPIES[copies]
    if wait:
        end = '<span class="hint">Queued</span>' if wait == "queued" else data(f"{percent}%", "hint")
        spoken = "queued" if wait == "queued" else f"{percent}%"
        return (
            f'<button class="btn copy-btn" type="button" data-copies="{copies}" aria-busy="true" aria-label="Copy: waits for the Save, {spoken}" '
            f'title="Copy waits for the Save">{ico("more" if wait == "queued" else "play")}Copy{end}</button>'
        )
    return (
        f'<button class="btn copy-btn" type="button" data-copies="{copies}" title="{title}">{ico("edit") if pencil else ""}Copy'
        f'{hint("Ctrl+C")}</button>'
    )


def version_targets(sizes: tuple[str, str, str] = ("26.7", "19.0", "26.7"), limit: str = "50 MB", selected: int = 2) -> str:
    """The 4 targets with the new name of target 1. `sizes`: Source, Fit 20 MB, Fit 50 MB. `limit`: the limit of the clip."""
    return (
        '<div class="targets" role="radiogroup" aria-label="Export target">'
        + target(1, TARGET_SOURCE, sizes[0], limit, selected=selected == 1)
        + target(2, "Fit 20 MB", sizes[1], "20 MB", selected=selected == 2)
        + target(3, "Fit 50 MB", sizes[2], "50 MB", selected=selected == 3)
        + target(4, "Custom")
        + "</div>"
    )


def version_editor(
    title: str,
    state: str,
    copies: str,
    clip_badge: str = BADGE_ORIGINAL,
    percent: int = 0,
    original: str = "",
    wait: str = "",
    extra: str = "",
    queue: str = "",
    ghosts: tuple[tuple[float, float], ...] = (),
    quick_open: bool = False,
) -> str:
    """The editor of the Malenia clip (selection 0:12.0 to 0:46.0, target Fit 20 MB) in one state of section 16."""
    panel = (
        '<h2 class="label">Export</h2>'
        + version_targets()
        + size_meter("19.0", "20 MB", 95, "1600 x 900 · 60 fps · 34.0 s")
        + version_actions(state, percent, original, quick_open=quick_open)
    )
    return editor(
        title,
        line=timeline(60, "eldenring", 12, 46, 23.4, ghosts=ghosts),
        panel=panel,
        tool_row=tools(),
        extra=extra,
        queue=queue or QUEUE_IDLE,
        copy=copy_button(copies, wait, percent),
        **{**MALENIA_TRIM, "clip_badge": clip_badge},
    )


def editor_save() -> str:
    """Edits that are not saved: Save is the primary action, and Copy gives the edited clip after a Save."""
    return version_editor("Editor, edits not saved", "save", "save")


def editor_save_running() -> str:
    """A Save job of these edits runs: the main button shows its progress, and the editor is not locked."""
    return version_editor("Editor, Save in progress", "running", "save", percent=12, queue=queue_button(running=1, percent=12))


def editor_saved() -> str:
    """Saved and not changed. The clipboard had the original of this clip, so it has the edited version now."""
    done = snackbar("check", "Copied", kbd("Ctrl", "V"), BADGE_EDITED + button("Folder"))
    return version_editor("Editor, saved", "saved", "edited", BADGE_EDITED, original="47.1", extra=done, queue=queue_button(done=1))


def editor_copy_waiting() -> str:
    """Ctrl+C with edits that are not saved: a Save job with a copy waits behind the job of a different clip."""
    waiting = snackbar("more", "Copy queued", actions=button("Cancel"))
    return version_editor(
        "Editor, Copy waits for its Save",
        "queued",
        "save",
        wait="queued",
        extra=waiting,
        queue=queue_button(running=1, queued=1, percent=62),
    )


def editor_original() -> str:
    """After Original: the clip is the original again, the edits stay, and Save makes the edited version again."""
    back = snackbar("check", "Original", kbd("Ctrl", "V"), BADGE_ORIGINAL)
    return version_editor("Editor, the original again", "save", "save", extra=back)


def editor_save_none() -> str:
    """A clip with no edit that fits the target: nothing to save, and Copy copies the original."""
    panel = (
        '<h2 class="label">Export</h2>'
        + version_targets(("17.6", "17.6", "17.6"), "20 MB")
        + size_meter("17.6", "20 MB", 88, "1600 x 900 · 60 fps · 30.0 s")
        + infobar("info", "Already fits", tip=TIP_FITS, role="status", tip_cls="help--end")
        + version_actions("none", quick=False)
    )
    return editor(
        "Editor, no edits",
        clip_title="Ceiling shot",
        meta="Rocket League · Fri 4 Dec, 19:58 · 0:30 · 1600 x 900 · 60 fps",
        clip_badge=badge("17.6", "20 MB"),
        scene="rocketleague",
        time="<b>0:11.3</b> / 0:30.0",
        length="30.0 s",
        length_title="Selection: 0:00.0 to 0:30.0",
        file="Rocket League 2026-12-04 19-58-33.mp4",
        line=timeline(30, "rocketleague", 0, 30, 11.3),
        panel=panel,
        queue=QUEUE_IDLE,
        copy=copy_button("original"),
    )


def editor_quick_cut() -> str:
    """Quick cut has the pointer: its tooltip, and the hatched bar of the range that it uses (the instant copy with no encode)."""
    return version_editor("Editor, Quick cut and its range", "save", "save", ghosts=((12, 46),), quick_open=True)


def editor_save_keys() -> str:
    """The Keys list of the editor with the keys of Save, Save as new and Copy."""
    return version_editor("Editor, keys of Save", "save", "save", extra=keys_list(VERSION_KEYS))


def editor_save_advanced() -> str:
    """The highest panel: Advanced on, Custom, Smooth, an info bar and the 3 buttons.

    The clip has an edited version of Fit 50 MB. The target is new, so the edits are not saved.
    """
    custom = (
        '<label class="target is-selected"><span class="hint">4</span><input class="visually-hidden" type="radio" name="target" checked>'
        f'<span class="radio-mark"></span><span class="target-name">Custom</span>{badge("62.5", "100 MB")}</label>'
    )
    panel = (
        '<h2 class="label">Export</h2>'
        '<div class="targets" role="radiogroup" aria-label="Export target">'
        + target(1, TARGET_SOURCE, "63.3", "100 MB")
        + target(2, "Fit 20 MB", "19.0", "20 MB")
        + target(3, "Fit 50 MB", "47.5", "50 MB")
        + custom
        + "</div>"
        + custom_fields("Limit", "100", "1080p")
        + smooth_row()
        + size_meter("62.5", "100 MB", 62.5, "1920 x 1080 · 60 fps · 20.0 s")
        + infobar("warning", "Game running", tip="An export uses the graphics card and can lower the FPS of the game.", role="status", tip_cls="help--end")
        + version_actions("save", original="95.0")
    )
    return editor(
        "Editor, Save with Advanced on",
        line=timeline(30, "valorant", 4, 24, 11.3),
        panel=panel,
        tool_row=tools(),
        queue=QUEUE_IDLE,
        status_html=recorder_status(STATUS_100),
        copy=copy_button("save"),
        **{**CLUTCH, "clip_badge": badge("47.5", "50 MB", edited=True)},
    )


def library_edited() -> str:
    """2 clips with an edited version. A Save job of the Malenia clip is done, and the clipboard did not change."""
    grid = grid_with({"Malenia, finally": "is-new"}, {"Malenia, finally": EDITED_MALENIA, "Clutch 1v3 on Ascent": EDITED_CLUTCH})
    saved = snackbar("check", "Saved", actions=BADGE_EDITED + button("Copy"))
    return library("Library, clips with an edited version", grid=grid, extra=saved, queue=queue_button(done=1))


def library_edited_menu() -> str:
    """The menu of a card with an edited version: Save as new and Original. It opens above, because there is no room below."""
    grid = grid_with({"Malenia, finally": "is-hover"}, {"Malenia, finally": EDITED_MALENIA, "Clutch 1v3 on Ascent": EDITED_CLUTCH})
    card_menu = f'<div class="mock-menu" style="top: 185px; left: 17px">{menu(CARD_MENU_EDITED, aria="Clip")}</div>'
    return library("Library, menu of a clip with an edited version", grid=grid, extra=card_menu, queue=QUEUE_IDLE)


def library_original() -> str:
    """After Original from the card menu: the card shows the original again, with its length and its size."""
    grid = grid_with({"Malenia, finally": "is-new"}, {"Clutch 1v3 on Ascent": EDITED_CLUTCH})
    back = snackbar("check", "Original", actions=BADGE_ORIGINAL)
    return library("Library, a clip is the original again", grid=grid, extra=back, queue=QUEUE_IDLE)


VERSION_JOBS = [
    job("Malenia, finally", "Fit 20 MB", "running", percent=62, kind="save"),
    job("Ace on Mirage", "Fit 20 MB", "queued", kind="save"),
    job("Clutch 1v3 on Ascent", "Quality 80", "queued", kind="new", cls="job--last"),
    job("Ceiling shot", "Fit 20 MB", "done", size="16.9", limit="20 MB", kind="save"),
    job("Widow 4k", "100 MB", "done", size="62.5", limit="100 MB", kind="new"),
]


def export_queue_save() -> str:
    """Save jobs and Save as new jobs in the queue: the tag New, and the pencil on the size badge of a done Save."""
    return library(
        "Export queue, Save and Save as new",
        grid=grid_with({}, {"Ceiling shot": EDITED_CEILING}),
        overlay=queue_panel(VERSION_JOBS),
        queue=queue_button(running=1, queued=2, percent=62, is_open=True),
    )


def components_versions() -> str:
    """Each state of section 16 on one sheet."""
    malenia = DAYS[1][1][0]
    edited_over = {**malenia, "edited": True, "size": "21.3", "limit": "20 MB", "length": "0:38", "original": "47.1 MB", "over": True}
    jobs = f'<section class="queue" role="dialog" aria-label="Queue" style="position: static"><ul class="job-list" aria-label="Exports">{"".join(VERSION_JOBS)}</ul></section>'
    body = (
        doc("h1", "fn8 v2 components: clip versions")
        + doc(
            "p",
            "One clip has its original and at most one edited version. Save makes the edited version, Save as new makes a separate clip, "
            'and Original deletes the edited version. Add "#light" to the address for the light theme.',
            "sheet-lead",
        )
        + doc("h2", "Size badge: the pencil cell says that the file is the edited version")
        + row(
            specimen("Original", BADGE_ORIGINAL),
            specimen("Edited version", BADGE_EDITED),
            specimen("Edited version, over the limit", badge("21.3", "20 MB", over=True, edited=True)),
            specimen("Tag of a new clip", kind_tag()),
        )
        + doc("h2", "Save: the main button of the export panel has 5 states")
        + row(
            specimen("Edits not saved", save_button("save"), "specimen--panel"),
            specimen("Nothing to save", save_button("none"), "specimen--panel"),
            specimen("The Save job waits", save_button("queued"), "specimen--panel"),
        )
        + row(
            specimen("The Save job runs", save_button("running", 62), "specimen--panel"),
            specimen("Saved and not changed", save_button("saved"), "specimen--panel"),
        )
        + doc("h2", "The buttons of the panel: Save, Save as new, Original and Quick cut")
        + row(
            specimen("No edit: only Copy has work", version_actions("none", quick=False), "specimen--panel"),
            specimen("Edits not saved, no edited version", version_actions("save"), "specimen--panel"),
            specimen("Saved: Original is on", version_actions("saved", original="47.1"), "specimen--panel"),
        )
        + doc("h2", "Copy: the button of the editor header shows what it copies")
        + row(
            specimen("The original", copy_button("original")),
            specimen("The edited version, at once", copy_button("edited")),
            specimen("Edits not saved: Save, then copy", copy_button("save")),
            specimen("Its Save job waits", copy_button("save", "queued")),
            specimen("Its Save job runs", copy_button("save", "running", 62)),
        )
        + doc("h2", "Snackbars")
        + row(
            specimen("Save is done, the clipboard has the edited version", snackbar("check", "Copied", kbd("Ctrl", "V"), BADGE_EDITED + button("Folder"))),
            specimen("Save is done, the clipboard did not change", snackbar("check", "Saved", actions=BADGE_EDITED + button("Copy"))),
            specimen("Save as new or Quick cut is done", snackbar("check", "Saved", actions=kind_tag() + badge("26.7", "50 MB") + button("Copy"))),
        )
        + row(
            specimen("Ctrl+C with edits that are not saved", snackbar("more", "Copy queued", actions=button("Cancel"))),
            specimen("Original", snackbar("check", "Original", actions=BADGE_ORIGINAL)),
            specimen("Original, and the clipboard had the edited version", snackbar("check", "Original", kbd("Ctrl", "V"), BADGE_ORIGINAL)),
        )
        + doc("h2", "Clip card: the card shows the current version")
        + row(
            specimen("Original", card(malenia, "Yesterday"), "specimen--card"),
            specimen("Edited version", card({**malenia, **EDITED_MALENIA}, "Yesterday"), "specimen--card"),
            specimen("Edited version, hover", card({**malenia, **EDITED_MALENIA}, "Yesterday", "is-hover"), "specimen--card"),
            specimen("Edited version over its limit", card(edited_over, "Yesterday"), "specimen--card"),
        )
        + doc("h2", "Menus and keys")
        + row(
            specimen("Card with an edited version", menu(CARD_MENU_EDITED, aria="Clip with an edited version")),
            specimen("Editor: More", menu(VERSION_MENU, aria="Clip in the editor")),
            specimen("Keys: editor", keys_list(VERSION_KEYS)),
        )
        + doc("h2", "Queue: a Save as new job has the tag New, and a done Save has the pencil")
        + row(jobs)
    )
    return page("Components: clip versions", body, sheet=True)


# ---------------------------------------------------------------- first run

STEP_TIPS = {
    1: "fn8 records with the encoder of your graphics card, which keeps the FPS cost low.",
    2: "fn8 makes each clip fit this limit, and you can change it in Settings.",
    3: "In a game, F8 saves the last 30 s, so press F8 now to test it.",
}


def stepper(current: int) -> str:
    names = ["Encoder", "Limit", "Key"]
    parts = []
    for index, name in enumerate(names, 1):
        state = "is-done" if index < current else "is-current" if index == current else ""
        step_mark = ico("check") if index < current else str(index)
        current_attr = ' aria-current="step"' if index == current else ""
        tip = help_tip(name, STEP_TIPS[index]) if index == current else ""
        parts.append(f'<li class="step{" " + state if state else ""}"{current_attr}><span class="step-mark">{step_mark}</span>{name}{tip}</li>')
    return '<ol class="stepper" aria-label="Setup steps">' + '<li class="step-line" aria-hidden="true"></li>'.join(parts) + "</ol>"


def first_run(title: str, step: int, content: str, next_label: str = "Next", next_disabled: bool = False, next_focus: bool = False) -> str:
    next_class = "btn--primary" + (" is-focus" if next_focus else "")
    foot = (
        '<div class="firstrun-foot">'
        + button("Skip", cls="btn--quiet")
        + '<div class="inline-control">'
        + (button("Back") if step > 1 else "")
        + button(next_label, "Enter", next_class, "disabled" if next_disabled else "")
        + "</div></div>"
    )
    body = (
        topbar("setup")
        + f'<main class="screen"><div class="firstrun">{stepper(step)}<div class="firstrun-body">{content}</div>{foot}</div>'
        + statusbar("Setup", data(f"{step}/3"), keys=False)
        + "</main>"
    )
    return page(title, body)


def check_row(kind: str, name: str, detail: str = "", tip: str = "", action: str = "") -> str:
    return (
        f'<li class="check">{mark(kind)}<span class="check-name">{name}</span>{data(detail, "check-data") if detail else ""}'
        f'{help_tip(name, tip, "help--end") if tip else ""}{action}</li>'
    )


def first_run_1() -> str:
    content = '<ul class="checks">' + check_row("ok", "Recorder") + check_row("ok", "Encoder", "h264_nvenc 1600x900 60 fps 4.94 Mbps") + "</ul>"
    return first_run("First run, step 1", 1, content, next_focus=True)


def first_run_1_failed() -> str:
    content = (
        '<ul class="checks">'
        + check_row("ok", "Recorder")
        + check_row(
            "fail",
            "Encoder",
            "Cannot open the NVENC encoder",
            "fn8 needs an NVIDIA graphics card (GTX 900 series or newer) and a current driver.",
            button("Retry"),
        )
        + "</ul>"
    )
    return first_run("First run, step 1, encoder error", 1, content, next_disabled=True)


def first_run_2() -> str:
    def choice(size: str, name: str, detail: str, selected: bool) -> str:
        return (
            f'<label class="choice{" is-selected" if selected else ""}"><input class="visually-hidden" type="radio" name="limit"{" checked" if selected else ""}>'
            f'<span class="radio-mark"></span><span class="choice-size">{size}</span><span>{name}</span>{data(detail, "choice-data")}</label>'
        )

    content = (
        '<div class="choices" role="radiogroup" aria-label="Discord upload limit">'
        + choice("20 MB", "Discord free", "1600 x 900 · 60 fps", True)
        + choice("50 MB", "Nitro Basic", "1920 x 1080 · 60 fps", False)
        + "</div>"
    )
    return first_run("First run, step 2", 2, content)


def first_run_3() -> str:
    content = '<span class="keycap keycap--hero keycap--listening">F8</span>' f'<p class="inline-control" role="status">{mark("wait")}Press F8</p>'
    return first_run("First run, step 3", 3, content, next_label="Finish", next_disabled=True)


def first_run_3_done() -> str:
    content = (
        '<span class="keycap keycap--hero keycap--pressed">F8</span>'
        f'<p class="inline-control" role="status">{mark("ok")}Received</p>'
        f'<div class="inline-control">{slider(60, "Sound volume")}{data("60")}{icon_button("play", "Play sound")}{button("Change key")}</div>'
    )
    return first_run("First run, step 3, key received", 3, content, next_label="Finish", next_focus=True)


# ---------------------------------------------------------------- sheets


def doc(tag: str, text: str, cls: str = "") -> str:
    """Text about the design on a sheet. It is not UI text, so the word limit does not apply."""
    class_html = f' class="{cls}"' if cls else ""
    return f"<{tag}{class_html} data-doc>{text}</{tag}>"


def specimen(label: str, content: str, cls: str = "") -> str:
    return f'<div class="specimen{" " + cls if cls else ""}">{content}{doc("small", label)}</div>'


def lane_specimen(kind: str, gain: int, muted: bool) -> str:
    """One sound lane with no other row."""
    return f'<div class="timeline" style="--seconds: 60">{lane(kind, 1, [(0, 60)], 60, gain, muted)}</div>'


def stage_specimen(content: str) -> str:
    """A small player with a part that lies on the picture."""
    return f'<div class="player" style="flex: none; width: 320px; height: 180px"><div class="footage footage--eldenring">{content}</div></div>'


def row(*items: str) -> str:
    return f'<div class="sheet-row">{"".join(items)}</div>'


def components() -> str:
    sample = DAYS[0][1][0]
    plain = DAYS[0][1][1]
    over = DAYS[0][1][2]
    tokens = ["--bg", "--surface", "--surface-raised", "--surface-hover", "--selected", "--control-press", "--stroke", "--stroke-control", "--text-tertiary", "--text-secondary", "--text", "--mid", "--inv"]
    swatches = "".join(f'<span class="swatch-token" data-doc><i style="background: var({name})"></i>{name}</span>' for name in tokens)
    type_rows = "".join(
        f'<tr><td style="font: var({name})" data-doc>{sample_text}</td><td class="dim" data-doc>{name}</td><td class="dim" data-doc>{use}</td></tr>'
        for name, sample_text, use in [
            ("--font-display", "19.0", "Predicted size, large key"),
            ("--font-title", "20 MB", "Choice in the first run"),
            ("--font-subtitle", "Malenia, finally", "Clip title in the editor"),
            ("--font-body-strong", "Clutch 1v3 on Ascent", "Names, active values"),
            ("--font-body", "Save copy", "Text, controls"),
            ("--font-caption-strong", "TODAY", "Labels (uppercase)"),
            ("--font-caption", "Valorant · 21:30", "Data, key hints, tooltips"),
        ]
    )
    fit_foot = (
        f'<div class="card-progress">{data("62%")}'
        '<div class="progress" role="progressbar" aria-valuenow="62" aria-valuemin="0" aria-valuemax="100" aria-label="Fit 20 MB">'
        '<div class="progress-fill" style="width: 62%"></div></div></div>' + button("Cancel")
    )
    no_pipe = f'<div class="status" role="status" aria-label="The recorder is not running">{ico("state-off")}<span>Not running</span>{button("Start")}</div>'
    custom = (
        '<div class="targets" role="radiogroup" aria-label="Export target">'
        + target(3, "Fit 50 MB", "26.7", "50 MB")
        + target(4, "Custom", "24.0", "25 MB", selected=True)
        + '</div><div class="custom-fields">'
        '<span>Limit</span><div><input class="input input--number" type="text" value="25" aria-label="Limit in MB"><span class="field-unit">MB</span></div>'
        f'<span>Height</span><div>{select("Source", "Height")}</div>'
        f'<span>FPS</span><div>{select("60", "FPS")}</div></div>'
    )
    notices = [
        ("error", "Export failed", "", "The encoder returned an error, and the original clip did not change.", button("Retry")),
        ("error", "Settings not saved", CONFIG_PATH, "fn8 cannot write the settings file.", ""),
        ("warning", "No frames", "", "Set the game to borderless mode, because exclusive full screen can stop the capture.", ""),
        ("warning", "F8 clash", "Medal", "Medal is running and also uses F8, so change the key in one program.", ""),
        ("warning", "Game key", "G", "Games and chat use this key, so a function key is safer.", ""),
        ("warning", "No key", "F8", "If the game runs as administrator, fn8 cannot see the key.", button("Retry")),
        ("warning", "Low quality", "", "120 s is long for 20 MB, so use a shorter selection or Fit 50 MB.", ""),
        ("warning", "30 fps", "", "A selection of 52 s or less keeps 60 fps.", ""),
        ("warning", "Game running", "", "An export uses the graphics card and can lower the FPS of the game.", ""),
        ("info", "Already fits", "", "This clip already fits 20 MB, so Save copy or Copy is enough.", ""),
        ("info", "Buffer restarts", "", "The buffer starts again with the new settings.", ""),
        ("ok", "F8 works", "", "fn8 received the key and played the save sound.", ""),
    ]
    notice_html = "".join(specimen(kind, infobar(kind, title, detail, tip, actions), "specimen--bar") for kind, title, detail, tip, actions in notices)
    body = (
        doc("h1", "fn8 v2 components")
        + doc("p", 'Each state that the screen mockups do not show. Add "#light" to the address for the light theme.', "sheet-lead")
        + doc("h2", "Color tokens")
        + row(swatches)
        + doc("h2", "Type: Cascadia Mono, weights 400 and 700")
        + f'<table class="sheet-table"><tbody>{type_rows}</tbody></table>'
        + doc("h2", "Help glyph: the only place for an explanation")
        + row(
            specimen("Rest", f'<span class="inline-control">Limit{help_tip("Limit", "Discord free is 20 MB and Nitro Basic is 50 MB.")}</span>'),
            specimen(
                "Hover or keyboard focus",
                f'<span class="inline-control">Limit{help_tip("Limit", "Discord free is 20 MB and Nitro Basic is 50 MB.", is_open=True)}</span>',
                "specimen--tip",
            ),
        )
        + doc("h2", "Marks: a state is a symbol")
        + row(*[specimen(MARKS[kind][2], mark(kind)) for kind in MARKS])
        + doc("h2", "Buttons")
        + row(
            specimen("Standard", button("Copy")),
            specimen("Hover", button("Copy", cls="is-hover")),
            specimen("Pressed", button("Copy", cls="is-press")),
            specimen("Focus", button("Copy", cls="is-focus")),
            specimen("Disabled", button("Save copy", attrs="disabled")),
            specimen("Key hint", button("Copy", "Ctrl+C")),
            specimen("Done, 2 s", button("Copied", icon="check")),
            specimen("Primary", button("Fit", cls="btn--primary")),
            specimen("Primary, hover", button("Fit", cls="btn--primary is-hover")),
            specimen("Primary, pressed", button("Fit", cls="btn--primary is-press")),
            specimen("Quiet", button("Skip", cls="btn--quiet")),
            specimen("Symbol", icon_button("more", "More")),
            specimen("Symbol, hover", icon_button("bin", "Delete", "Del", "is-hover")),
            specimen("Symbol, quiet", icon_button("volume", "Mute", "M", "icon-btn--quiet")),
        )
        + row(
            specimen("Large, full width", button("Export", "Ctrl+Enter", "btn--primary btn--large btn--block"), "specimen--panel"),
            specimen("Full width", button("Save copy", "Ctrl+S", "btn--block"), "specimen--panel"),
        )
        + doc("h2", "Inputs")
        + row(
            specimen("Switch, on", switch("Buffer", True, "Buffer")),
            specimen("Switch, off", switch("Buffer", False, "Buffer")),
            specimen("Switch, disabled", switch("Cap", False, disabled=True)),
            specimen("Segments", segmented(["20 MB", "50 MB", "Custom"], "50 MB", "Limit")),
            specimen("Select", select("30 s", "Length")),
            specimen("Number", '<span class="inline-control"><input class="input input--number" type="text" value="25" aria-label="Limit in MB"><span class="field-unit">MB</span></span>'),
            specimen("Number, disabled", '<input class="input input--number" type="text" value="50" disabled aria-label="Cap in GB">'),
            specimen("Slider", slider(60, "Volume")),
            specimen("Select box", f'<span class="inline-control"><span class="check-mark">{ico("check")}</span><span class="check-mark is-checked">{ico("check")}</span></span>'),
        )
        + row(
            specimen("Search", '<label class="search"><span class="kbd">/</span><input type="text" placeholder="Search" aria-label="Search clips"></label>'),
            specimen("Search, focus", '<label class="search is-focus"><span class="kbd">/</span><input type="text" value="shot" aria-label="Search clips"></label>'),
            specimen("Found text", f'<p data-content>Ceiling <mark>shot</mark></p>'),
            specimen("Key", '<span class="keycap">F8</span>'),
            specimen("Key, listening", '<span class="keycap keycap--listening">F8</span>'),
            specimen("Key, pressed", '<span class="keycap keycap--pressed">F8</span>'),
        )
        + doc("h2", "Size badge: fits and over the limit differ by symbol, fill and weight")
        + row(
            specimen("Fits", badge("18.4", "20 MB")),
            specimen("Fits, 50 MB", badge("47.1", "50 MB")),
            specimen("Over the limit", badge("21.3", "20 MB", over=True)),
            specimen("Over, 1,000 MB or more", badge("1.24 GB", "20 MB", over=True)),
        )
        + row(
            specimen("Predicted, fits", size_meter("19.0", "20 MB", 95, "1600 x 900 · 60 fps · 34.0 s"), "specimen--panel"),
            specimen("Predicted, over: hatch after the limit", size_meter("26.7", "20 MB", 74.9, "1600 x 900 · 60 fps · 34.0 s", "+6.7 MB", 74.9), "specimen--panel"),
        )
        + doc("h2", "Info bars: a mark, 1 to 3 words, data, help, 1 action")
        + row(notice_html)
        + doc("h2", "Snackbars")
        + row(
            specimen("Copied", snackbar("check", "Copied", kbd("Ctrl", "V"))),
            specimen("Deleted, Undo for 8 s", snackbar("", "Deleted", actions=button("Undo", "Ctrl+Z"))),
            specimen("Copied a clip over its limit", snackbar("cross", "Over 20 MB", actions=button("Fit", cls="btn--primary"))),
            specimen("Saved a copy", snackbar("check", "Saved", actions=badge("26.7", "50 MB") + button("Copy"))),
            specimen("Fit complete", snackbar("check", "Copied", kbd("Ctrl", "V"), badge("19.0", "20 MB") + button("Delete original"))),
        )
        + doc("h2", "Menus and key lists")
        + row(
            specimen("Card: More", menu(CARD_MENU, aria="Clip")),
            specimen("Card over its limit", menu([("Fit", "", "active")] + [(a, b, "") for a, b, _ in CARD_MENU[:2]] + CARD_MENU[5:], aria="Clip over the limit")),
            specimen("Editor: More", menu(EDITOR_MENU, aria="Clip")),
            specimen("Sort", menu([("Newest", "", "checked"), ("Oldest", "", ""), ("Largest", "", ""), ("Smallest", "", "")], aria="Sort")),
            specimen("Add game", program_menu("blender.exe")),
            specimen("Add game, nothing runs", '<div class="menu" role="menu" aria-label="Add game, nothing runs"><div class="menu-item is-active" role="menuitem" tabindex="-1"><span>Browse…</span></div></div>'),
            specimen("Keys: library", keys_list(LIBRARY_KEYS)),
            specimen("Keys: editor", keys_list(EDITOR_KEYS)),
        )
        + doc("h2", "Recorder status: the same shapes as the tray icons")
        + row(*[specimen(name, status(name)) for name in STATUS], specimen("no pipe connection", no_pipe))
        + doc("h2", "Clip card states")
        + row(
            specimen("Rest", card(plain), "specimen--card"),
            specimen("Hover: select box, star, More", card(plain, state="is-hover"), "specimen--card"),
            specimen("Keyboard focus", card(sample, state="is-focus"), "specimen--card"),
            specimen("Selected", card(sample, state="is-selected"), "specimen--card"),
            specimen("Over its limit", card(over), "specimen--card"),
            specimen("Copied, 2 s", card({**plain, "copied": True}), "specimen--card"),
            specimen("Rename", card(sample, state="is-rename"), "specimen--card"),
            specimen("Fit in progress", card(over, foot=fit_foot), "specimen--card"),
            specimen("New clip, 2 s", card(plain, state="is-new"), "specimen--card"),
            specimen("During a drag", card(plain, state="is-dragging"), "specimen--card"),
        )
        + doc("h2", "Edit tools: Split, Remove and the speed apply to the part at the playhead")
        + row(
            specimen("No edit yet: Undo is disabled", tools(undo=False)),
            specimen("The part at the playhead is removed, at 2x", tools(speed="2x", removed=True, parts=True)),
        )
        + row(specimen("During an export", tools(locked=True)))
        + doc("h2", "Sound lanes: gray is the peak level, the solid shape is the average level, the height is dB")
        + row(
            specimen("0 dB", lane_specimen("game", 0, False)),
            specimen("-12 dB: the waveform gets lower", lane_specimen("game", -12, False)),
        )
        + row(
            specimen("+6 dB: the peak level is over 0 dB (inverse)", lane_specimen("game", 6, False)),
            specimen("A track with pauses: the flat line is silence", lane_specimen("discord", 0, False)),
        )
        + row(specimen("Muted: inverse toggle, crossed speaker, outline with no fill", lane_specimen("discord", 0, True)))
        + doc("h2", "Timeline: cuts, speed, text, and the hatch of Save copy")
        + row(
            specimen(
                "Parts at 2x and 0.5x, a removed part, 2 text items. Save copy uses 0:12 to 0:20 and 0:26 to 0:46.",
                timeline(
                    60,
                    "eldenring",
                    12.4,
                    45.6,
                    30.0,
                    tracks=[("mix", 0, False)],
                    splits=(16, 20.4, 26.2, 34, 40),
                    removed=((20.4, 26.2),),
                    speeds=((12.4, 16, "2x"), (34, 40, "0.5x")),
                    texts=((13, 19, "WAIT FOR IT", False), (36, 44, "FINALLY", True)),
                    ghosts=((12, 20), (26, 46)),
                ),
            )
        )
        + doc("h2", "On the picture: crop frame and text item")
        + row(
            specimen("Crop 9:16 at the left", stage_specimen(crop_frame(0.0, "506 x 900"))),
            specimen("Text, size S", stage_specimen(video_text("FINALLY", 50, 70, 10))),
            specimen("Text, size L, the user types", stage_specimen(video_text("FINA", 50, 50, 22, "is-editing"))),
        )
        + doc("h2", "Custom target")
        + row(specimen("Custom is selected: 3 fields show", custom, "specimen--panel"))
        + doc("h2", "Setting rows")
        + row(
            specimen(
                "Limit, Custom",
                setting(
                    "Limit",
                    "Discord free is 20 MB and Nitro Basic is 50 MB, and each new clip fits this limit.",
                    segmented(["20 MB", "50 MB", "Custom"], "Custom", "Limit")
                    + '<input class="input input--number" type="text" value="25" aria-label="Limit in MB"><span class="field-unit">MB</span>',
                ),
                "specimen--bar",
            ),
            specimen(
                "Key, listening",
                setting("Key", "Press the new key, or press Esc to cancel.", '<span class="keycap keycap--listening">F8</span>' + button("Cancel", "Esc")),
                "specimen--bar",
            ),
            specimen(
                "Cap, off",
                setting(
                    "Cap",
                    TIP_STORAGE_NONE,
                    '<input class="input input--number" type="text" value="50" disabled aria-label="Cap in GB"><span class="field-unit">GB</span>' + switch("Cap", False),
                ),
                "specimen--bar",
            ),
        )
    )
    return page("Components", body, sheet=True)


TRAY_STATES = [
    ("off", "Off", "An empty square frame", "fn8: off"),
    ("buffering", "Buffering", "A square frame with a solid square in the center", "fn8: buffering Valorant, 30 s, 20 MB"),
    ("saving", "Saving", "A solid square with a down arrow, for 1 s", "fn8: saving clip"),
    ("error", "Error", "A solid triangle with an exclamation mark", "fn8: Encoder stopped"),
]


def tray_image(state: str, size: int) -> str:
    """The picture of a tray icon. Auto is a proposal (section 17.7): its pictures are in icons/tray/, and fn8 has no ICO file for it."""
    return f"../icons/tray/auto-{size}.png" if state == "auto" else f"../icons/preview/{state}-{size}.png"


def tray_taskbar(theme: str, states: list[str]) -> str:
    icons = "".join(f'<img src="{tray_image(state, 16)}" alt="{state}">' for state in states)
    return f'<div class="taskbar taskbar--{theme}">{icons}<span data-doc>21:30<br>04/12/2026</span></div>'


def tray_table(states: list[tuple[str, str, str, str]]) -> str:
    """One row for each state: the 4 sizes on both taskbars, the 16 px image 8 times larger, and the tooltip."""
    rows = ""
    for state, name, shape, tooltip in states:
        sizes = "".join(
            f'<span class="swatch swatch--{theme}"><img src="{tray_image(state, size)}" width="{size}" height="{size}" alt="{name}, {size} px, {theme} taskbar"></span>'
            for theme in ("dark", "light")
            for size in (16, 20, 24, 32)
        )
        zoom = "".join(
            f'<span class="swatch swatch--zoom swatch--{theme}"><img src="{tray_image(state, 16)}" alt="{name}, 16 px, 8 times larger, {theme} taskbar"></span>'
            for theme in ("dark", "light")
        )
        file = "A proposal, no file" if state == "auto" else f"assets/tray/{state}.ico"
        rows += (
            f'<tr><td data-doc><b>{name}</b><br><span class="dim">{file}</span></td><td data-doc>{shape}</td>'
            f'<td><div class="inline-control">{sizes}</div></td><td><div class="inline-control">{zoom}</div></td><td class="dim" data-doc>{tooltip}</td></tr>'
        )
    head = "".join(doc("th", text) for text in ("State", "Shape", "Dark and light taskbar", "16 px, 8 times larger", "Tooltip"))
    return f'<table class="sheet-table"><thead><tr>{head}</tr></thead><tbody>{rows}</tbody></table>'


def tray_icons() -> str:
    states = [state for state, _, _, _ in TRAY_STATES]
    body = (
        doc("h1", "fn8 v2 tray icons")
        + doc(
            "p",
            "White shapes with a black edge. The white shape shows on a dark taskbar. The black edge and the black marks show on a light taskbar. "
            "No icon has a hue or a curve. Each size has its own drawing in whole pixels.",
            "sheet-lead",
        )
        + doc("h2", "The 4 states at 16, 20, 24 and 32 px")
        + tray_table(TRAY_STATES)
        + doc("h2", "In the taskbar at 100% scale")
        + row(specimen("Dark taskbar", tray_taskbar("dark", states)), specimen("Light taskbar", tray_taskbar("light", states)))
    )
    return page("Tray icons", body, sheet=True)


# ---------------------------------------------------------------- the buffer follows the games (WP-D12)

# The Buffer switch of the top bar has 3 states: Off, Auto (fn8 waits for a game) and On. The buffer records a
# game or the desktop. The styles of this section are at the end of components.css.
# The older pages keep the top bar of version 2. Each game and each number is invented.

TIP_FOLLOW = "When you turn the buffer off, the next game starts it again."
TIP_FOLLOW_OFF = "When you turn the buffer off, it stays off until you turn it on."
TIP_DESKTOP = "fn8 records the desktop while no game runs, so the buffer and the microphone stay on."
TIP_CAPTURE_SOURCE = "Window shows only the game, and fn8 uses the monitor if the window gives no frames for 3 s."
TIP_NOW_DESKTOP = "fn8 records the desktop now, because no game runs."
TIP_NOW_AUTO = "fn8 waits for a game, so use Add game if your game runs."

DESKTOP_TAG = '<span class="kind-tag">Desktop</span>'

# view: (data-state, data-source, symbol, text on the screen, full text for the tooltip and the screen reader)
BUFFER_VIEWS = {
    "auto": ("auto", "", "state-auto", "<span>Auto</span>", "Auto. The buffer starts when a game has focus."),
    "game": ("buffering", "game", "state-buffering", data("Valorant · 30 s · 20 MB"), "Buffering: Valorant, 30 s, 20 MB"),
    "desktop": ("buffering", "desktop", "state-buffering", DESKTOP_TAG + data("30 s · 20 MB"), "Buffering: the desktop, 30 s, 20 MB"),
    "off": ("off", "", "state-off", "<span>Off</span>", "Off. The next game starts the buffer."),
    "off-stays": ("off", "", "state-off", "<span>Off</span>", "Off. The buffer stays off until you turn it on."),
}

_status_numbers = itertools.count(1)


def buffer_rest(view: str, follow: bool) -> str:
    """The first cell of the Buffer switch: the state with no recording. While the buffer records, the setting gives the word."""
    if view in ("game", "desktop"):
        return "auto" if follow else "off"
    return "auto" if view == "auto" else "off"


def buffer_title(view: str, follow: bool) -> str:
    """What a click on the Buffer switch does."""
    if view == "auto":
        return "Start now: fn8 records the desktop"
    if view == "off":
        return "Start now"
    if not follow:
        return "Stop: the buffer stays off"
    return "Stop for this game" if view == "game" else "Stop: back to Auto"


def buffer_switch(view: str, follow: bool = True, status_id: str = "") -> str:
    """The Buffer switch of section 17: 2 cells. The first cell reads Auto or Off, the second cell reads On."""
    rest = buffer_rest(view, follow)
    described = f' aria-describedby="{status_id}"' if status_id else ""
    checked = " checked" if view in ("game", "desktop") else ""
    return (
        f'<label class="switch" data-rest="{rest}" title="{buffer_title(view, follow)}"><span>Buffer</span>'
        f'<input class="visually-hidden" type="checkbox" role="switch" aria-label="Buffer"{described}{checked}>'
        f'<span class="switch-cells" aria-hidden="true"><span class="switch-cell switch-cell--off">{rest.capitalize()}</span>'
        '<span class="switch-cell switch-cell--on">On</span></span></label>'
    )


def buffer_topbar(active: str, view: str, follow: bool = True) -> str:
    """The top bar of section 17. `view`: auto, game, desktop or off. `follow`: capture.auto_buffer."""
    number = next(_status_numbers)
    status_id = "buffer-status" if number == 1 else f"buffer-status-{number}"
    state, source, icon, text, full = BUFFER_VIEWS["off-stays" if view == "off" and not follow else view]
    source_html = f' data-source="{source}"' if source else ""
    status_html = f'<div class="status" id="{status_id}" data-state="{state}"{source_html} role="status" aria-label="{full}" title="{full}">{ico(icon)}{text}</div>'
    return topbar(active, status_html=status_html, switch_html=buffer_switch(view, follow, status_id))


def buffer_auto() -> str:
    """fn8 waits for a game: nothing records."""
    return library("Buffer: Auto", top=buffer_topbar("library", "auto"))


def buffer_game() -> str:
    """A game records. The first cell of the switch reads Auto: after the game, fn8 waits again."""
    return library("Buffer: a game records", top=buffer_topbar("library", "game"))


def buffer_desktop() -> str:
    """The desktop records: the tag Desktop is where the name of the game is."""
    return library("Buffer: the desktop records", top=buffer_topbar("library", "desktop"))


def buffer_off() -> str:
    """The user turned the buffer off while a game runs. The next game starts the buffer again."""
    return library("Buffer: Off", top=buffer_topbar("library", "off"))


def capture_rows(follow: bool = True, desktop: bool = False, tip: str = "") -> str:
    """The section Capture with its 2 new rows. `tip`: the row whose tooltip is open, "follow" or "desktop"."""
    return (
        setting("Follow games", TIP_FOLLOW if follow else TIP_FOLLOW_OFF, switch("Follow games", follow), tip_open=tip == "follow")
        + setting("Desktop", TIP_DESKTOP, switch("Desktop", desktop), tip_open=tip == "desktop")
        + setting("Source", TIP_CAPTURE_SOURCE, segmented(["Window", "Monitor"], "Window", "Source"))
        + setting("Max FPS", "fn8 uses 30 fps when a long clip needs it to stay sharp.", select("60", "Max FPS"))
        + setting("Pointer", "Shows the mouse pointer in the clip.", switch("Pointer", True))
    )


def capture_view(title: str, view: str, follow: bool = True, desktop: bool = False, tip: str = "") -> str:
    return settings("Capture", capture_rows(follow, desktop, tip), title=title, top=buffer_topbar("settings", view, follow))


def settings_capture_follow() -> str:
    """The default: Follow games is on, Desktop is off, and fn8 waits for a game."""
    return capture_view("Settings, Capture, Follow games", "auto", tip="follow")


def settings_capture_desktop() -> str:
    """Desktop is on: the buffer records the desktop at once, with no click on the top bar."""
    return capture_view("Settings, Capture, Desktop on", "desktop", desktop=True, tip="desktop")


def settings_capture_follow_off() -> str:
    """Follow games is off, and the user turned the buffer off: it stays off."""
    return capture_view("Settings, Capture, Follow games off", "off", follow=False, tip="follow")


def components_buffer() -> str:
    """Each state of section 17 on one sheet."""

    def bar(label: str, view: str, follow: bool = True) -> str:
        return row(specimen(label, f'<div style="width: 720px">{buffer_topbar("library", view, follow)}</div>'))

    def rows(label: str, content: str, room: int = 0) -> str:
        return specimen(label, f'<div style="width: 440px; padding-bottom: {room}px">{content}</div>')

    def click(follow: bool, state: str, view: str, then: str) -> str:
        sends = "on: false" if view in ("game", "desktop") else "on: true"
        return (
            f'<tr><td data-doc>{"On" if follow else "Off"}</td><td data-doc><b>{state}</b></td><td>{buffer_switch(view, follow)}</td>'
            f'<td class="dim" data-doc>{sends}</td><td data-doc>{then}</td><td class="dim" data-doc>{buffer_title(view, follow)}</td></tr>'
        )

    head = "".join(doc("th", text) for text in ("Follow games", "State", "Switch", "A click sends", "Then", "Title of the switch"))
    clicks = (
        click(True, "Auto", "auto", "On. fn8 records the desktop. The next game takes its place, and after that game the desktop records again.")
        + click(True, "On, a game", "game", "Off until this game closes. Then Auto, or the desktop if Desktop is on.")
        + click(True, "On, the desktop", "desktop", "Auto. Each game still starts the buffer.")
        + click(True, "Off", "off", "On. fn8 records again.")
        + click(False, "Auto", "auto", "On. fn8 records the desktop until a game has focus.")
        + click(False, "On", "game", "Off. No game starts the buffer.")
        + click(False, "Off", "off", "On. Games start the buffer again.")
    )
    body = (
        doc("h1", "fn8 v2 components: the buffer follows the games")
        + doc(
            "p",
            "The Buffer switch keeps 2 cells. The first cell names the state with no recording: Auto (fn8 waits for a game) or Off. "
            'The status at its left shows what records: a game by its name, the desktop by the tag Desktop. Add "#light" to the address for the light theme.',
            "sheet-lead",
        )
        + doc("h2", "Top bar with Follow games on (the default)")
        + bar("Auto: fn8 waits for a game, nothing records", "auto")
        + bar("On: a game records", "game")
        + bar("On: the desktop records", "desktop")
        + bar("Off: the user turned the buffer off while a game runs. The next game starts it again.", "off")
        + doc("h2", "Top bar with Follow games off")
        + bar("Auto: fn8 waits for a game, as with Follow games on", "auto", False)
        + bar("On: the first cell reads Off, because a click turns the buffer off until the next click", "game", False)
        + bar("Off: it stays off, and no game starts the buffer", "off", False)
        + doc("h2", "A click on the switch: each click sends Request::SetBuffer")
        + f'<table class="sheet-table"><thead><tr>{head}</tr></thead><tbody>{clicks}</tbody></table>'
        + doc("h2", "Settings > Capture: the 2 new rows")
        + row(
            rows("The default", setting("Follow games", TIP_FOLLOW, switch("Follow games", True)) + setting("Desktop", TIP_DESKTOP, switch("Desktop", False))),
            rows("Desktop on", setting("Follow games", TIP_FOLLOW, switch("Follow games", True)) + setting("Desktop", TIP_DESKTOP, switch("Desktop", True))),
        )
        + row(
            rows("Tooltip of Follow games, on", setting("Follow games", TIP_FOLLOW, switch("Follow games", True), tip_open=True), 48),
            rows("Tooltip of Follow games, off", setting("Follow games", TIP_FOLLOW_OFF, switch("Follow games", False), tip_open=True), 48),
            rows("Tooltip of Desktop", setting("Desktop", TIP_DESKTOP, switch("Desktop", False), tip_open=True), 48),
        )
        + doc("h2", "Settings > Games: the row Now")
        + row(
            rows("A game records", now_row("Valorant")),
            rows("The desktop records", setting("Now", TIP_NOW_DESKTOP, ico("state-buffering") + DESKTOP_TAG)),
            rows("fn8 waits for a game", setting("Now", TIP_NOW_AUTO, ico("state-auto") + "<span>None</span>")),
        )
        + doc("h2", "The symbols of the recorder state")
        + row(
            specimen("Off", ico("state-off")),
            specimen("Auto (new)", ico("state-auto")),
            specimen("Buffering", ico("state-buffering")),
            specimen("Saving", ico("state-saving")),
            specimen("Error", ico("state-error")),
        )
        + doc("h2", "Not proposed: 3 cells that the user selects")
        + row(
            specimen(
                "Auto is a state that fn8 goes to. It is not a value that the user selects: the engine has no request for it.",
                f'<div class="inline-control"><span>Buffer</span>{segmented(["Off", "Auto", "On"], "Auto", "Buffer")}</div>',
            )
        )
    )
    return page("Components: the buffer follows the games", body, sheet=True)


def tray_auto() -> str:
    """The proposed tray icon of Auto, with the 4 icons that fn8 ships."""
    auto = ("auto", "Auto", "The 4 corners of the frame of Off: the sides are open", "fn8: auto, waits for a game")
    buffering = ("buffering", "Buffering", TRAY_STATES[1][2], "fn8: buffering Valorant, 30 s, 20 MB<br>fn8: buffering the desktop, 30 s, 20 MB")
    states = [TRAY_STATES[0], auto, buffering, TRAY_STATES[2], TRAY_STATES[3]]
    names = [state for state, _, _, _ in states]
    body = (
        doc("h1", "fn8 v2 tray icons: a proposal for Auto")
        + doc(
            "p",
            "With the default settings, fn8 is in Auto each time that no game runs. Proposal A gives Auto its own icon, so that the icon of Off means only: "
            "no game starts the buffer. Proposal B keeps the 4 icons: Auto shows the icon of Off, as now, and only the tooltip says Auto. The owner decides.",
            "sheet-lead",
        )
        + doc("h2", "A: the 5 states at 16, 20, 24 and 32 px")
        + tray_table(states)
        + doc("h2", "While fn8 waits for a game, at 100% scale")
        + row(
            specimen("A, dark taskbar: the icon of Auto", tray_taskbar("dark", ["auto"])),
            specimen("A, light taskbar", tray_taskbar("light", ["auto"])),
        )
        + row(
            specimen("B, dark taskbar: the icon of Off", tray_taskbar("dark", ["off"])),
            specimen("B, light taskbar", tray_taskbar("light", ["off"])),
        )
        + doc("h2", "A: the 5 icons in one taskbar")
        + row(specimen("Dark taskbar", tray_taskbar("dark", names)), specimen("Light taskbar", tray_taskbar("light", names)))
    )
    return page("Tray icons: Auto", body, sheet=True)


PAGES = {
    "library": ("Library", "Hover on a card, a clip over its limit, the Copied state", library_default),
    "library-select": ("Library, multi-select", "3 clips selected, the selection toolbar", library_select),
    "library-search": ("Library, search and sort", "Found text, the open Sort menu", library_search),
    "library-empty": ("Library, empty", "One line and one action", library_empty),
    "library-error": ("Error: encoder", "Status.state = error", library_error),
    "library-save-failed": ("Error: save failed", "The buffer is still on", library_save_failed),
    "library-over": ("Error: new clip over the limit", "The warning bar and the new card", library_over),
    "editor": ("Editor", "3 sound lanes, edit tools, targets, predicted size", editor_ready),
    "editor-cuts": ("Editor, cuts", "A split at the playhead, a removed part, the new size", editor_cuts),
    "editor-speed": ("Editor, cuts and speed", "Parts at 2x and 0.5x", editor_speed),
    "editor-crop": ("Editor, crop 9:16 and text", "Crop frame, text item, output format", editor_crop),
    "editor-mix": ("Editor, old clip", "One Mix lane", editor_mix),
    "editor-over": ("Editor, clip over the limit", "Cross, hatch after the limit, amount over the limit", editor_over),
    "editor-edits-over": ("Editor, over the limit after edits", "A slow part makes the clip too long", editor_edits_over),
    "editor-exporting": ("Editor, export in progress", "Progress, locked tools and timeline", editor_exporting),
    "editor-failed": ("Editor, export failed", "Info bar with Retry", editor_failed),
    "editor-done": ("Editor, export complete", "Copied", editor_done),
    "editor-keys": ("Editor, keys", "The list that the Keys button opens", editor_keys),
    "settings": ("Settings: Clip", "With an open help tooltip", settings_clip),
    "settings-capture": ("Settings: Capture", "Game window or monitor", settings_capture),
    "settings-audio": ("Settings: Audio", "Discord voice, microphone, loudness", settings_audio),
    "settings-save": ("Settings: Save", "Save key, sound, volume", settings_save),
    "settings-storage": ("Settings: Storage", "Folder and cap", settings_storage),
    "settings-games": ("Settings: Games", "Now, Folders and the index with 11 games", settings_games),
    "settings-games-many": ("Settings: Games, 44 games", "The index scrolls, the page does not", settings_games_many),
    "settings-games-search": ("Settings: Games, search", "Found text and the count 3/44", settings_games_search),
    "settings-games-add": ("Settings: Games, Add game", "No game now, the menu with the programs that run", settings_games_add),
    "settings-games-added": ("Settings: Games, program added", "The new row after 2 clicks", settings_games_added),
    "settings-games-folder": ("Settings: Games, folder added", "A second folder and its 3 games", settings_games_folder),
    "settings-games-off": ("Settings: Games, a game is off", "Its switch turns it on again", settings_games_off),
    "settings-games-ignored": ("Settings: Games, Ignore", "A program that is not a game, with Undo", settings_games_ignored),
    "settings-games-missing": ("Settings: Games, folder missing", "The drive is not connected", settings_games_missing),
    "settings-games-empty": ("Settings: Games, no games", "No launcher game and no folder", settings_games_empty),
    "settings-games-auto-off": ("Settings: Games, Auto start off", "Only an added program starts the buffer", settings_games_auto_off),
    "settings-games-keys": ("Settings: Games, keys", "The Keys list of the section", settings_games_keys),
    "settings-app": ("Settings: App", "Startup, theme, config file", settings_app),
    "settings-advanced-off": ("Settings: Clip, Advanced off", "The new row Resolution and the switch Advanced", settings_advanced_off),
    "settings-resolution-smaller": ("Settings: Clip, resolution above the game", "1440p on a game picture of 1920 x 1080", settings_resolution_smaller),
    "settings-resolution-low": ("Settings: Clip, low quality", "A fixed size under the quality floor", settings_resolution_low),
    "settings-advanced": ("Settings: Clip, Advanced on", "The large limits and the 7 rows of Advanced", settings_advanced),
    "settings-advanced-bitrate": ("Settings: Advanced, bitrate", "Size is Bitrate, and Limit shows No limit", settings_advanced_bitrate),
    "settings-advanced-quality": ("Settings: Advanced, quality", "Size is Quality, and Floor does not apply", settings_advanced_quality),
    "settings-advanced-gpu": ("Settings: Advanced, GPU list", "Each graphics card with its encoders", settings_advanced_gpu),
    "settings-advanced-amd": ("Settings: Advanced, AMD", "The encoder status with av1_amf", settings_advanced_amd),
    "settings-advanced-no-av1": ("Settings: Advanced, no AV1", "A graphics card with H.264 only", settings_advanced_no_av1),
    "settings-advanced-no-encoder": ("Settings: Advanced, no encoder", "The error state of the encoder status", settings_advanced_no_encoder),
    "editor-export-advanced": ("Editor: export, Advanced on", "Custom with a size mode, a limit of 100 MB and a resolution", editor_export_advanced),
    "editor-export-bitrate": ("Editor: export with a bitrate", "No limit: a badge with no mark, a meter with no bar", editor_export_bitrate),
    "editor-export-quality": ("Editor: export with a quality value", "The predicted size is an estimate", editor_export_quality),
    "editor-export-queued": ("Editor: export queued", "The button shows Queued, the editor is not locked", editor_export_queued),
    "editor-export-done": ("Editor: export done", "The snackbar Copied and the Queue button", editor_export_done),
    "export-queue": ("Export queue", "1 job runs, 2 wait, 2 are done", export_queue),
    "export-queue-running": ("Export queue, 1 running", "The queue in the editor", export_queue_running),
    "export-queue-done": ("Export queue, done", "Edit, Copy and Folder for each new clip", export_queue_done),
    "export-queue-failed": ("Export queue, failed and cancelled", "The error text and Retry", export_queue_failed),
    "export-queue-empty": ("Export queue, empty", "The queue in the settings", export_queue_empty),
    "export-queue-waiting": ("Export queue, waiting", "Wait for game: the queue waits while a game records", export_queue_waiting),
    "editor-save": ("Editor: edits not saved", "Save, Save as new and Original in the export panel", editor_save),
    "editor-save-running": ("Editor: Save in progress", "The main button shows the progress of its job", editor_save_running),
    "editor-saved": ("Editor: saved", "The pencil on the size badge, Saved, and Original is on", editor_saved),
    "editor-copy-waiting": ("Editor: Copy waits for its Save", "Ctrl+C with edits that are not saved", editor_copy_waiting),
    "editor-original": ("Editor: the original again", "After Original: the edits stay", editor_original),
    "editor-save-none": ("Editor: no edits", "Nothing to save, Copy copies the original", editor_save_none),
    "editor-quick-cut": ("Editor: Quick cut", "The button of the instant copy and the range that it uses", editor_quick_cut),
    "editor-save-keys": ("Editor: keys of Save", "Ctrl+S, Ctrl+Shift+S and Ctrl+C", editor_save_keys),
    "editor-save-advanced": ("Editor: Save, Advanced on", "The highest panel still fits", editor_save_advanced),
    "library-edited": ("Library: edited versions", "The pencil on the size badge of 2 cards", library_edited),
    "library-edited-menu": ("Library: menu of an edited clip", "Save as new and Original", library_edited_menu),
    "library-original": ("Library: the original again", "After Original from the card menu", library_original),
    "export-queue-save": ("Export queue, Save and Save as new", "The tag New and the pencil of a done Save", export_queue_save),
    "components-versions": ("Components: clip versions", "Each state of Save, Copy and the edited mark", components_versions),
    "first-run-1": ("First run 1: encoder", "The check passed", first_run_1),
    "first-run-1-failed": ("First run 1: encoder error", "The check failed", first_run_1_failed),
    "first-run-2": ("First run 2: limit", "20 MB or 50 MB", first_run_2),
    "first-run-3": ("First run 3: key", "Waiting for the key", first_run_3),
    "first-run-3-done": ("First run 3: key received", "The key and the sound work", first_run_3_done),
    "components": ("Components", "Each state of each component", components),
    "tray-icons": ("Tray icons", "The 4 monochrome icons on both taskbars", tray_icons),
    "buffer-auto": ("Buffer: Auto", "fn8 waits for a game, and nothing records", buffer_auto),
    "buffer-game": ("Buffer: a game records", "The name of the game, and the switch is On", buffer_game),
    "buffer-desktop": ("Buffer: the desktop records", "The tag Desktop in the place of the game", buffer_desktop),
    "buffer-off": ("Buffer: Off", "Off for the game that runs now", buffer_off),
    "settings-capture-follow": ("Settings: Capture, Follow games", "The 2 new rows with their default values", settings_capture_follow),
    "settings-capture-desktop": ("Settings: Capture, Desktop on", "The buffer records the desktop at once", settings_capture_desktop),
    "settings-capture-follow-off": ("Settings: Capture, Follow games off", "Off stays until the next click", settings_capture_follow_off),
    "components-buffer": ("Components: the buffer follows the games", "Each state of the top bar, each click, the 2 rows", components_buffer),
    "tray-auto": ("Tray icons: Auto", "A proposal: a 5th icon for the state Auto", tray_auto),
}


def index() -> str:
    links = "".join(
        f'<a href="{name}.html" data-doc><span><b>{title}</b><br><span class="dim">{note}</span></span><span class="dim">{name}.html</span></a>'
        for name, (title, note, _) in PAGES.items()
    )
    body = (
        doc("h1", "fn8 UI design, version 2")
        + doc(
            "p",
            "Black and white, terminal style, square corners, few words. Each mockup is 1280 x 800 and shows the content area below the Windows title bar. "
            'Add "#light" to the address of a mockup for the light theme.',
            "sheet-lead",
        )
        + doc("h2", "Mockups")
        + f'<div class="sheet-list">{links}</div>'
    )
    return page("Index", body, sheet=True)


def build() -> dict[str, str]:
    """Returns each file name with its content."""
    global _tip_numbers, _status_numbers
    files = {}
    for name, (_, _, make) in PAGES.items():
        _tip_numbers = itertools.count(1)  # the ids of the tooltips start again on each page
        _status_numbers = itertools.count(1)  # and so do the ids of the recorder status
        files[f"{name}.html"] = make()
    files["index.html"] = index()
    return files


def main() -> int:
    SCREENS.mkdir(parents=True, exist_ok=True)
    files = build()
    for stale in SCREENS.glob("*.html"):
        if stale.name not in files:
            stale.unlink()
    for name, text in files.items():
        (SCREENS / name).write_text(text, encoding="utf-8", newline="\n")
    print(f"build: wrote {len(files)} files to {SCREENS}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
