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
    # Speakers (section 22). A lane or a row that is folded, and one that is unfolded.
    "fold": "M5 3 L11 8 L5 13 Z",
    "unfold": "M3 5 H13 L8 11 Z",
    # fn8 recognized a voice: 4 bars of a voice print.
    "voice": "M1 6 H3 V10 H1 Z M5 2.5 H7 V13.5 H5 Z M9 5 H11 V11 H9 Z M13 7 H15 V9 H13 Z",
    # The lines of a speaker show on the video: a picture with a line of text. And hidden: a picture with a slash.
    "subs": "M1 2 H15 V14 H1 Z M3 4 V12 H13 V4 Z M5 8.5 H11 V10.5 H5 Z",
    "subs-off": "M1 2 H15 V14 H1 Z M3 4 V12 H13 V4 Z M4.5 10.5 L10.5 4.5 L11.5 5.5 L5.5 11.5 Z",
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
    The value `highlight` of the item: the label of a clip with a highlight (section 20), a cell at the left of the length.
    The flag `auto`: the clip is in the list Highlights, so it has no star, and the state "is-expiring" adds the cell `Expires next`.
    """
    title, game, over = item["title"], item["game"], item.get("over", False)
    favorite = item.get("favorite", False)
    edited = item.get("edited", False)
    highlight = item.get("highlight", "")
    line1 = marked(title or game, query)
    line2 = f"{marked(game, query)} · {item['time']}" if title else item["time"]
    seconds = int(item["length"].split(":")[0]) * 60 + int(item["length"].split(":")[1])
    megabytes = f'{item["size"]} of {item["limit"].split()[0]} megabytes'
    label = f"{title + ', ' if title else ''}{game}, {highlight + ', ' if highlight else ''}{seconds} seconds, {megabytes}{', over the limit' if over else ''}"
    file_name = f"{game} {FILE_DAY.get(day, '2026-12-01')} {item['time'].replace(':', '-')}-33.mp4"
    tooltip = f"{file_name} · 1600 x 900 · 60 fps"
    favorite_label = "Unfavorite" if favorite else "Favorite"
    if not foot:
        if over:
            main = button("Fit", cls="btn--primary", attrs=f'aria-label="Fit {item["limit"]}" title="Fit {item["limit"]}"')
        elif item.get("copied"):
            main = button("Copied", icon="check", attrs='aria-live="polite"')
        elif item.get("auto"):
            main = button("Keep", cls="keep-btn", attrs='title="Keep (K)"')
        else:
            main = button("Copy")
        foot = f'{badge(item["size"], item["limit"], over, edited)}{main}'
    if edited:
        label += ", edited"
        tooltip += f' · Edited, original {item["original"]}'
    if "is-rename" in state:
        line1 = f'<input class="input input--title is-focus" type="text" value="{escape(title or "")}" maxlength="80" aria-label="Clip title">'
    selected = "is-selected" in state
    star = (
        f'<button class="thumb-cell thumb-fav" type="button" aria-label="{favorite_label}" title="{favorite_label} (F)" '
        f'aria-pressed="{"true" if favorite else "false"}">{ico("star" if favorite else "star-off")}</button>'
    )
    length = data(item["length"], "thumb-cell thumb-length")
    if item.get("auto"):
        star = '<span class="thumb-cell thumb-expires">Expires next</span>' if "is-expiring" in state else ""
        label += ", expires next" if "is-expiring" in state else ""
    if highlight:
        length = f'<span class="thumb-end"><span class="thumb-cell thumb-highlight">{highlight}</span>{length}</span>'
    return (
        f'<article class="clip-card{" " + state if state else ""}" tabindex="0" aria-label="{escape(label)}" title="{escape(tooltip)}"'
        f'{SELECTED if selected else ""}>'
        f'<div class="thumb"><div class="footage footage--{SCENES[game]}"></div>'
        f'<label class="thumb-cell thumb-select"><input class="visually-hidden" type="checkbox" aria-label="Select"{" checked" if selected else ""}>'
        f'<span class="check-mark">{ico("check")}</span></label>'
        f"{star}"
        f'<button class="thumb-cell thumb-more" type="button" aria-label="More" title="More" aria-haspopup="menu">{ico("more")}</button>'
        f"{length}</div>"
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
    ("PageUp/PageDown", "Prev/Next"),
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

# The sounds of a 60 s clip, as parts of its length: (center, width, strength) of each fight in the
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


def lane(
    kind: str,
    number: int,
    kept: list[tuple[float, float]],
    seconds: float,
    gain: int = 0,
    muted: bool = False,
    levels: list[tuple[float, float]] | None = None,
) -> str:
    """One sound lane. `kept` gives the parts that the export keeps: the peak readout is their highest level.

    `levels`: the levels of a clip other than the default clip (section 22), else those of track_levels().
    """
    name = TRACK_NAMES[kind]
    levels = [(peak + gain, rms + gain) for peak, rms in (track_levels(kind) if levels is None else levels)]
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
    subs: tuple[tuple[float, float, str, str], ...] = (),
    subs_tag: str = "",
    highlights: tuple[tuple[float, str], ...] = (),
    subs_slots: dict[int, str] | None = None,
    levels: dict[str, list[tuple[float, float]]] | None = None,
) -> str:
    """The ruler, the text lane, the video and the sound lanes, with the marks of the edits.

    `splits` are the borders between parts. `removed` are the parts that the export drops. `speeds` are parts with
    a speed other than 1x: (start, end, speed). `texts` are text items: (start, end, text, selected). `ghosts` are
    the whole-second ranges that Save copy uses. `subs` are the subtitle lines of section 18: (start, end, text,
    state), and `subs_tag` is the tag of their source (`Mix`). `highlights` are the highlights of section 20: (time, kind).
    `subs_slots`: the lines that show at the same time as a different line (section 22): the number of a line and its
    slot. `levels`: the levels of the sound lanes of a clip other than the default clip, by track.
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
    if highlights:
        rows += highlight_lane(highlights, seconds)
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
    if subs:
        rows += sub_lane(subs, subs_tag, seconds, subs_slots)
    rows += f'<div class="tl-row tl-row--video"><div class="tl-head"><span class="label">Video</span></div><div class="tl-body filmstrip">{frames}</div></div>'
    rows += "".join(lane(kind, number, kept, seconds, gain, muted, (levels or {}).get(kind)) for number, (kind, gain, muted) in enumerate(tracks, 1))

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
    marks += "".join(f'<div class="highlight-line" style="left: {percent(time)}"></div>' for time, _ in highlights)
    marks += f'<div class="playhead" style="left: {percent(playhead)}"></div>'
    classes = "timeline" + (" timeline--highlights" if highlights else "") + (" timeline--text" if texts else "") + (" timeline--subs" if subs else "") + (" is-locked" if locked else "")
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
    panel_label: str = "Export",
    top: str = "",
    mode: str = "Editor",
) -> str:
    """One editor screen. `length` is the length of the export. `stage` is what lies on the picture (crop, text).

    `queue`: the Queue button of the status bar. `status_html`: a recorder status other than the default.
    `copy`: the Copy button of the header in a state of section 16. `more`: the More button with its open menu.
    `panel_label`: the name of the right panel (section 18: the tab that shows). `top`: a top bar other than that of version 2.
    `mode`: the word of the status bar (section 22: `Subtitles` in the workspace).
    """
    header = (
        '<header class="editor-header">'
        f'<a class="icon-btn" href="library.html" aria-label="Library" title="Library (Esc)">{ico("back")}{hint("Esc")}</a>'
        + button("Prev", "PgUp", attrs='title="Previous clip (PageUp)"')
        + button("Next", "PgDn", attrs='title="Next clip (PageDown)"')
        + f'<div class="editor-heading"><h1 class="editor-title"><button class="editor-title-btn" type="button" data-content aria-label="Rename {escape(clip_title)}" title="Rename (F2)">{clip_title}</button></h1><p class="editor-meta" data-content>{meta}</p></div>'
        + f"{clip_badge}{copy or button('Copy', 'Ctrl+C')}{more or icon_button('more', 'More', attrs=OPENS_MENU)}"
        + "</header>"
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
        (top or topbar("library", status_html=status_html))
        + f'<main class="screen"><div class="editor">{header}{main}<aside class="panel" aria-label="{panel_label}">{panel}</aside></div>{extra}'
        + statusbar(mode, data(file, "path"), queue=queue)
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
    sections: dict[str, str] | None = None,
) -> str:
    """One settings section. `fill`: the section takes the height of the pane, so that a list in it scrolls and the page does not.

    `queue`: the Queue button of the status bar. `status_html`: a recorder status other than the default.
    `top`: a top bar other than that of version 2 (section 17). `sections`: a section list other than that of version 2 (section 18).
    """
    items = "".join(
        f'<li><a class="nav-item" href="{href}"{CURRENT if name == current else ""}><span>{name}</span></a></li>' for name, href in (sections or SECTIONS).items()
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
        + setting("Balance", "fn8 makes the game, the voices and the music about equally loud in each saved clip.", switch("Balance", False))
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

    `state`: "is-new" (added in the last 2 s) or "is-focus" (the keyboard focus is on the switch). `locked`: Auto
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
        + setting("Motion", "Short moves when a state changes, and Windows reduced motion turns them off.", switch("Motion", True))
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
    """Immediately after Export: the button shows Queued for 2 s, the editor is not locked, and the Queue button shows the progress."""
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

VERSION_KEYS = [row for row in EDITOR_KEYS if row[1] not in ("Export", "Save copy", "Copy", "Prev/Next", "Back")] + [
    ("Ctrl+S", "Save"),
    ("Ctrl+Shift+S", "Save as new"),
    ("Ctrl+C", "Copy"),
    ("Q", "Queue"),
    ("PageUp/PageDown", "Prev/Next"),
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


def save_advanced_panel(label: bool = True) -> str:
    """The highest export panel: Advanced on, Custom, Smooth, an info bar and the 3 buttons. `label`: the panel starts with its label (section 18: with its tabs)."""
    custom = (
        '<label class="target is-selected"><span class="hint">4</span><input class="visually-hidden" type="radio" name="target" checked>'
        f'<span class="radio-mark"></span><span class="target-name">Custom</span>{badge("62.5", "100 MB")}</label>'
    )
    return (
        ('<h2 class="label">Export</h2>' if label else "")
        + '<div class="targets" role="radiogroup" aria-label="Export target">'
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


def editor_save_advanced() -> str:
    """The highest panel: Advanced on, Custom, Smooth, an info bar and the 3 buttons.

    The clip has an edited version of Fit 50 MB. The target is new, so the edits are not saved.
    """
    panel = save_advanced_panel()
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
    ("auto", "Auto", "The 4 corners of the frame of Off: the sides are open", "fn8: auto, waits for a game"),
    ("buffering", "Buffering", "A square frame with a solid square in the center", "fn8: buffering Valorant, 30 s, 20 MB"),
    ("saving", "Saving", "A solid square with a down arrow, for 1 s", "fn8: saving clip"),
    ("error", "Error", "A solid triangle with an exclamation mark", "fn8: Encoder stopped"),
]


def tray_image(state: str, size: int) -> str:
    """The picture of a tray icon: the pixels of assets/tray/<state>.ico (make_icons.py)."""
    return f"../icons/preview/{state}-{size}.png"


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
        file = f"assets/tray/{state}.ico"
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
        + doc("h2", "The 5 states at 16, 20, 24 and 32 px")
        + tray_table(TRAY_STATES)
        + doc("h2", "In the taskbar at 100% scale")
        + row(specimen("Dark taskbar", tray_taskbar("dark", states)), specimen("Light taskbar", tray_taskbar("light", states)))
    )
    return page("Tray icons", body, sheet=True)


# ---------------------------------------------------------------- the buffer follows the games (WP-D12, WP-U11)

# The top bar has the 3 cells Off, Auto and On, the same 3 lines as the tray menu (owner, 2026-12-07, section
# 21.16 question 4). The selected cell is the mode that the user selected (Status.buffer_mode). The status at its
# left says what records: a game or the desktop. The older pages keep the top bar of version 2. Each game and each
# number is invented.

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
    "off": ("off", "", "state-off", "<span>Off</span>", "Off. The buffer stays off until you select Auto or On."),
}

# The 3 cells, in the order of the tray menu: (word, title: what the mode does).
BUFFER_MODES = (
    ("Off", "No game starts the buffer until you select Auto or On"),
    ("Auto", "A game with focus starts the buffer, and its exit stops it"),
    ("On", "fn8 records now: the game, else the desktop"),
)

# The mode that the user selected when the top bar shows `view`, if no other mode is given.
DEFAULT_MODE = {"auto": "Auto", "game": "Auto", "desktop": "Auto", "off": "Off"}

_status_numbers = itertools.count(1)


def buffer_cells(mode: str, status_id: str = "") -> str:
    """The 3 cells Off, Auto and On of the top bar. `mode`: the selected cell (Status.buffer_mode)."""
    described = f' aria-describedby="{status_id}"' if status_id else ""
    cells = "".join(
        f'<button class="segment" type="button" role="radio" aria-checked="{"true" if word == mode else "false"}" '
        f'tabindex="{0 if word == mode else -1}" title="{title}">{word}</button>'
        for word, title in BUFFER_MODES
    )
    return (
        f'<div class="inline-control buffer-mode" data-mode="{mode.lower()}" style="padding-right: 16px"><span>Buffer</span>'
        f'<div class="segmented" role="radiogroup" aria-label="Buffer"{described}>{cells}</div></div>'
    )


def buffer_topbar(active: str, view: str, mode: str = "") -> str:
    """The top bar of sections 17 and 21. `view`: auto, game, desktop or off. `mode`: the selected cell, else that of DEFAULT_MODE."""
    number = next(_status_numbers)
    status_id = "buffer-status" if number == 1 else f"buffer-status-{number}"
    state, source, icon, text, full = BUFFER_VIEWS[view]
    source_html = f' data-source="{source}"' if source else ""
    status_html = f'<div class="status" id="{status_id}" data-state="{state}"{source_html} role="status" aria-label="{full}" title="{full}">{ico(icon)}{text}</div>'
    return topbar(active, status_html=status_html, switch_html=buffer_cells(mode or DEFAULT_MODE[view], status_id))


def buffer_auto() -> str:
    """fn8 waits for a game: nothing records, and Auto is selected."""
    return library("Buffer: Auto", top=buffer_topbar("library", "auto"))


def buffer_game() -> str:
    """A game records in Auto: Auto stays selected, and the status names the game."""
    return library("Buffer: a game records", top=buffer_topbar("library", "game"))


def buffer_desktop() -> str:
    """Desktop is on: Auto records the desktop, and the tag Desktop is where the name of the game is."""
    return library("Buffer: the desktop records", top=buffer_topbar("library", "desktop"))


def buffer_off() -> str:
    """The user selected Off while a game runs. No game starts the buffer until Auto or On."""
    return library("Buffer: Off", top=buffer_topbar("library", "off"))


def buffer_on() -> str:
    """The user selected On and no game runs: fn8 records the desktop."""
    return library("Buffer: On", top=buffer_topbar("library", "desktop", "On"))


def capture_rows(desktop: bool = False, tip: bool = False) -> str:
    """The section Capture: the row Desktop first. `tip`: the tooltip of Desktop is open."""
    return (
        setting("Desktop", TIP_DESKTOP, switch("Desktop", desktop), tip_open=tip)
        + setting("Source", TIP_CAPTURE_SOURCE, segmented(["Window", "Monitor"], "Window", "Source"))
        + setting("Max FPS", "fn8 uses 30 fps when a long clip needs it to stay sharp.", select("60", "Max FPS"))
        + setting("Pointer", "Shows the mouse pointer in the clip.", switch("Pointer", True))
    )


def settings_capture_desktop() -> str:
    """Desktop is on: Auto records the desktop at once, with no click on the top bar."""
    return settings("Capture", capture_rows(desktop=True, tip=True), title="Settings, Capture, Desktop on", top=buffer_topbar("settings", "desktop"))


def components_buffer() -> str:
    """Each state of the top bar of sections 17 and 21 on one sheet."""

    def bar(label: str, view: str, mode: str = "") -> str:
        return row(specimen(label, f'<div style="width: 720px">{buffer_topbar("library", view, mode)}</div>'))

    def rows(label: str, content: str, room: int = 0) -> str:
        return specimen(label, f'<div style="width: 440px; padding-bottom: {room}px">{content}</div>')

    def click(state: str, mode: str, results: tuple[str, str, str]) -> str:
        cells = "".join(f"<td data-doc>{result or '<b>Selected</b>: no change'}</td>" for result in results)
        return f"<tr><td data-doc><b>{state}</b></td><td>{buffer_cells(mode)}</td>{cells}</tr>"

    head = "".join(doc("th", text) for text in ("State", "Cells", "A click on Off", "A click on Auto", "A click on On"))
    clicks = (
        click("Auto", "Auto", ("Off: no game starts the buffer.", "", "On: fn8 records the desktop now."))
        + click("Auto, a game", "Auto", ("Off: the game stops, and no game starts the buffer.", "", "On: the game records, and the desktop after it."))
        + click("On, the desktop", "On", ("Off: the recording stops.", "Auto: the recording stops, and the next game starts it.", ""))
        + click("Off", "Off", ("", "Auto: the game in front starts the buffer at once.", "On: fn8 records the game, else the desktop."))
    )
    body = (
        doc("h1", "fn8 v2 components: the buffer follows the games")
        + doc(
            "p",
            "The top bar has the 3 cells Off, Auto and On: the lines of the tray menu. The selected cell is the mode that you selected. "
            'The status at its left shows what records: a game by its name, the desktop by the tag Desktop. Add "#light" to the address for the light theme.',
            "sheet-lead",
        )
        + doc("h2", "Top bar")
        + bar("Auto: fn8 waits for a game, nothing records", "auto")
        + bar("Auto: a game records. Auto stays selected.", "game")
        + bar("Auto with Desktop on: the desktop records between games", "desktop")
        + bar("On: the desktop records, and a game takes its place while it runs", "desktop", "On")
        + bar("On: a game records", "game", "On")
        + bar("Off: nothing records, and no game starts the buffer", "off")
        + doc("h2", "A click on a cell: each click sends Request::SetBufferMode, the same request as the tray menu")
        + f'<table class="sheet-table"><thead><tr>{head}</tr></thead><tbody>{clicks}</tbody></table>'
        + doc("h2", "Settings > Capture: the row Desktop")
        + row(
            rows("Off (the default)", setting("Desktop", TIP_DESKTOP, switch("Desktop", False))),
            rows("On", setting("Desktop", TIP_DESKTOP, switch("Desktop", True))),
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
            specimen("Auto", ico("state-auto")),
            specimen("Buffering", ico("state-buffering")),
            specimen("Saving", ico("state-saving")),
            specimen("Error", ico("state-error")),
        )
    )
    return page("Components: the buffer follows the games", body, sheet=True)


def tray_auto() -> str:
    """The tray icon of Auto (the owner chose proposal A, 2026-12-06), with the 4 other icons that fn8 ships."""
    buffering = ("buffering", "Buffering", TRAY_STATES[2][2], "fn8: buffering Valorant, 30 s, 20 MB<br>fn8: buffering the desktop, 30 s, 20 MB")
    states = [TRAY_STATES[0], TRAY_STATES[1], buffering, TRAY_STATES[3], TRAY_STATES[4]]
    names = [state for state, _, _, _ in states]
    body = (
        doc("h1", "fn8 v2 tray icons: Auto")
        + doc(
            "p",
            "With the default settings, fn8 is in Auto each time that no game runs. The owner chose proposal A: Auto has its own icon, so that the icon of Off means only: "
            "no game starts the buffer. Proposal B (Auto shows the icon of Off) is below for comparison.",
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


# ---------------------------------------------------------------- subtitles (section 18, WP-D13)

# fn8 makes subtitles from the Mic and Discord tracks with a speech model on this PC, and the export burns
# them into the picture. Each word, each time and each number below is invented: build.py reads no sound
# and runs no model. The styles of this section are at the end of components.css.
#
# The colors of the subtitles are content of the video, not UI. They show on the picture, and in the color
# swatches of the style panel: the only hue outside a game picture (check.py has one exemption for
# `.sub-colors > .sub-swatch > i`).

TIP_SUB_STYLE = "Line shows 1 or 2 rows of text, and Word pop shows 1 to 3 large words."
TIP_SUB_POSITION = "Drag the subtitles on the picture, or use the arrow keys for steps of 1%."
TIP_SUB_LINES = "Each line shows while its words sound, and a click on a line moves the playhead to it."
TIP_SUB_LINES_MIX = "These lines come from the mixed sound, so game sound can give wrong words."
TIP_SUB_START = "Start makes subtitles from the Mic and Discord tracks on this PC, and no sound leaves it."
TIP_SUB_START_MIX = "Start makes subtitles from the mixed sound of this clip on this PC, and no sound leaves it."
TIP_SUB_MODEL = "The speech model is a file of 0.6 GB that fn8 downloads once and then uses with no network."
TIP_SUB_DOWNLOAD = "Download gets the speech model, and then fn8 makes the subtitles of this clip."
TIP_SUB_DOWNLOAD_FAILED = "fn8 cannot get the speech model, so check the network and try again."
TIP_SUB_CHECK_FAILED = "The file did not pass its check, so fn8 deleted it."
TIP_SUB_DISK = "The disk has less than 0.6 GB free, so make room and try again."
TIP_SUB_NO_SPEECH = "fn8 found no speech in the Mic and Discord tracks of this clip."
TIP_SUB_FAILED = "The speech model stopped with an error, and the clip did not change."
TIP_SUB_NO_VOICE = "This clip has no Mic track and no Discord track, so fn8 has no voice for subtitles."
TIP_SUB_GAME = "A subtitles job uses the processor and can lower the FPS of the game."
TIP_AUTO_SUBS = "After each save, fn8 makes the subtitles when no game records and no export runs."
TIP_AUTO_SUBS_OFF = "Download the model first, because automatic subtitles need it."
TIP_SUB_MODEL_NONE = "The speech model is a file of 0.6 GB, and fn8 downloads it only after a click."
TIP_SUB_MODEL_READY = "The speech model runs on this PC, and Remove gives the disk space back."

# The 6 colors of a palette. A hex field next to the palette takes each other color.
SUB_COLORS = [("White", "#FFFFFF"), ("Yellow", "#FFE600"), ("Green", "#5CFF5C"), ("Cyan", "#33E0FF"), ("Pink", "#FF5CCD"), ("Red", "#FF4D4D")]
SUB_WHITE, SUB_YELLOW = "#FFFFFF", "#FFE600"

# The height of the text as a part of the height of the export picture, and the default position
# (the bottom edge of the block, as a percent of the height).
SUB_SIZES = {"line": {"S": 0.04, "M": 0.055, "L": 0.07}, "pop": {"S": 0.08, "M": 0.11, "L": 0.14}}
SUB_DEFAULT_Y = {"line": 92, "pop": 72}
SUB_FONT = "Cascadia Mono"
SUB_FONTS = ["Arial", "Arial Black", "Bahnschrift", "Calibri", "Comic Sans MS", "Consolas", "Georgia", "Impact", "Segoe UI", "Tahoma", "Verdana"]

# The lines of the clip `Flick` (Valorant, 30 s): (start, end, text, track). They agree with the speech of the
# synthetic Discord and Mic lanes (SPEECH). Where 2 people speak at the same time, the later line waits.
FLICK_LINES = [
    (1.5, 2.7, "two pushing B main", "discord"),
    (4.5, 5.4, "one more heaven", "discord"),
    (8.2, 8.8, "on my way", "mic"),
    (9.0, 10.8, "he is low, he is one shot", "discord"),
    (12.3, 13.3, "last one on site", "discord"),
    (18.8, 20.2, "wait wait I got this", "mic"),
    (20.3, 21.8, "no way, no way", "discord"),
    (23.4, 24.6, "that was insane", "discord"),
    (24.9, 25.6, "nice flick", "mic"),
    (27.6, 28.5, "clip that", "discord"),
]

# The lines of the old clip `Widow 4k` (Overwatch 2, 30 s). It has one Mix track.
WIDOW_LINES = [
    (1.2, 2.4, "group up first", "mix"),
    (4.0, 6.2, "their Widow is top left", "mix"),
    (9.6, 13.4, "they have no shields left, push now, push with me on the left side", "mix"),
    (15.0, 15.8, "one", "mix"),
    (16.4, 17.2, "two", "mix"),
    (18.0, 19.5, "that is three", "mix"),
    (21.0, 23.2, "four, she got four of them", "mix"),
    (25.5, 27.0, "that goes in the clip", "mix"),
]

SUBTITLE_KEYS = (
    VERSION_KEYS[: VERSION_KEYS.index(("T", "Text")) + 1]
    + [("U", "Subtitles"), ("Up/Down", "Line"), ("Enter", "Edit line"), ("Shift+Enter", "Split line"), ("J", "Join lines")]
    + VERSION_KEYS[VERSION_KEYS.index(("T", "Text")) + 1 :]
)

# The More menu of the Subtitles panel.
SUBTITLE_MENU = [("Reset style", "", ""), None, ("Remove subtitles", "", "")]

# The settings with the section Subtitles, between Games and App.
SUB_SECTIONS = {**{name: href for name, href in SECTIONS.items() if name != "App"}, "Subtitles": "settings-subtitles.html", "App": SECTIONS["App"]}


def sub_states(lines: list[tuple[float, float, str, str]], selected: int = 0, muted: tuple[str, ...] = ()) -> tuple[tuple[float, float, str, str], ...]:
    """The lines with the state of each: "is-selected" (line number `selected`), "is-off" (its track is muted) or ""."""
    return tuple(
        (first, last, text, "is-selected" if number == selected else "is-off" if track in muted else "")
        for number, (first, last, text, track) in enumerate(lines, 1)
    )


def slot_class(slots: dict[int, str] | None, number: int) -> str:
    """The class of a bar whose line shows at the same time as a line of a different speaker (section 22)."""
    slot = (slots or {}).get(number, "")
    return f" sub-bar--{slot}" if slot else ""


def sub_lane(lines: tuple[tuple[float, float, str, str], ...], tag: str, seconds: float, slots: dict[int, str] | None = None) -> str:
    """The subtitle lane of the timeline: one bar for each line. The selected line has 2 ends that take a drag.

    A bar has no text: a line of 2 s is 24 px wide in a clip of 60 s. The list of the panel has the words.
    `slots`: lines that show at the same time as a line of a different speaker (section 22). The bar of such a
    line has half the height: the number of a line, and "upper" or "lower".
    """

    def percent(value: float) -> str:
        return f"{value / seconds * 100:.3f}%"

    bars = ""
    for number, (first, last, text, state) in enumerate(lines, 1):
        selected = state == "is-selected"
        note = ". Its track is muted." if state == "is-off" else ""
        bars += (
            f'<button class="text-bar sub-bar{" " + state if state else ""}{slot_class(slots, number)}" type="button" style="left: {percent(first)}; width: {percent(last - first)}" '
            f'aria-label="Line {number}: {escape(text)}" title="{clock(first)} to {clock(last)} · {escape(text)}{note}"{CURRENT if selected else ""}></button>'
        )
        if selected:
            bars += "".join(
                f'<div class="sub-end" role="slider" tabindex="0" aria-label="{name}" aria-valuemin="0" aria-valuemax="{seconds:g}" '
                f'aria-valuenow="{value:g}" aria-valuetext="{clock(value)}" style="left: {percent(value)}"></div>'
                for name, value in (("Line start", first), ("Line end", last))
            )
    tag_html = f'<span class="kind-tag" title="From the mixed sound">{tag}</span>' if tag else ""
    return (
        '<div class="tl-row tl-row--subs" role="group" aria-label="Subtitles">'
        f'<div class="tl-head"><span class="label">Subtitles</span>{tag_html}{data(str(len(lines)), "tl-head-data")}</div>'
        f'<div class="tl-body">{bars}</div></div>'
    )


def video_subs(
    words: list[str],
    style: str = "line",
    size: str = "M",
    now: int = -1,
    height: int = 330,
    left: float = 50,
    top: float | None = None,
    color: str = SUB_WHITE,
    highlight: str = SUB_YELLOW,
    font: str = "",
    state: str = "",
    attrs: str = "",
) -> str:
    """The subtitles on the picture. `words`: the words that show now. `now`: the current word (Word pop).

    `height`: the height of the picture in the mockup, in px: the text height is a part of it (SUB_SIZES).
    `left` and `top`: the center of the bottom edge of the block, in percent of the export picture.
    `state`: "is-selected" shows the frame, "is-dark" gives a dark text color its white edge.
    `attrs`: more attributes (section 22: the slot and the speaker of a line).
    """
    pixels = round(SUB_SIZES[style][size] * height)
    top = SUB_DEFAULT_Y[style] if top is None else top
    if style == "pop":
        inner = " ".join(f'<span class="is-now">{escape(word)}</span>' if index == now else f"<span>{escape(word)}</span>" for index, word in enumerate(words))
    else:
        inner = escape(" ".join(words))
    family = f"; font-family: '{font}', sans-serif" if font else ""
    return (
        f'<div class="video-subs{" " + state if state else ""}" data-style="{style}" data-size="{size}" role="group" tabindex="0" '
        f'aria-label="Subtitles on the picture" title="Drag to move" data-content {attrs}'
        f'style="left: {left:g}%; top: {top:g}%; font-size: {pixels}px; --sub-color: {color}; --sub-highlight: {highlight}{family}">{inner}</div>'
    )


def panel_tabs(current: str) -> str:
    """The 2 tabs of the right panel of the editor."""
    tabs = "".join(
        f'<button class="panel-tab" type="button" role="tab" aria-selected="{"true" if name == current else "false"}" title="{name} (U)">{name}</button>'
        for name in ("Export", "Subtitles")
    )
    return f'<div class="panel-tabs" role="tablist" aria-label="Panel">{tabs}</div>'


def sub_palette(name: str, value: str, disabled: bool = False) -> str:
    """6 color swatches and a hex field. `value`: the color now. A swatch is checked if it has that color."""
    off = " disabled" if disabled else ""
    cells = "".join(
        f'<button class="sub-swatch" type="button" role="radio" aria-checked="{"true" if color == value else "false"}" aria-label="{label}" '
        f'title="{label} · {color}"{off}><i style="background: {color}"></i></button>'
        for label, color in SUB_COLORS
    )
    group_off = ' aria-disabled="true"' if disabled else ""
    return (
        f'<div class="sub-colors" role="radiogroup" aria-label="{name}"{group_off}>{cells}</div>'
        f'<input class="input sub-hex" type="text" value="{value}" maxlength="7" aria-label="{name} as a hex value"{off}>'
    )


def sub_style(
    style: str = "line",
    size: str = "M",
    font: str = SUB_FONT,
    color: str = SUB_WHITE,
    highlight: str = SUB_YELLOW,
    position: str = "",
    font_missing: bool = False,
) -> str:
    """The style of the subtitles of the clip: 6 rows. Highlight applies to Word pop only.

    `font_missing`: the font of the clip is not on this PC, so the picture uses the default font.
    """

    def row(name: str, control: str, tip: str = "", title: str = "") -> str:
        title_html = f' title="{title}"' if title else ""
        return (
            f'<div class="sub-name"{title_html}><span class="label">{name}</span>{help_tip(name, tip, _sub_tip) if tip else ""}</div>'
            f'<div class="sub-control">{control}</div>'
        )

    pop = style == "pop"
    position = position or f"50% · {SUB_DEFAULT_Y[style]}%"
    missing = f'<span class="mark mark--mid" role="img" aria-label="Missing" title="This font is not on this PC, so fn8 uses {SUB_FONT}">{ico("bang")}</span>'
    return (
        f'<div class="sub-style" role="group" aria-label="Style" data-style="{style}">'
        + row("Style", segmented(["Line", "Word pop"], "Word pop" if pop else "Line", "Style"), TIP_SUB_STYLE)
        + row("Size", segmented(["S", "M", "L"], size, "Size"))
        + row("Font", (missing if font_missing else "") + select(font, "Font"))
        + row("Color", sub_palette("Color", color), title="The color of the text")
        + row("Highlight", sub_palette("Highlight", highlight, disabled=not pop), title="The color of the current word in Word pop")
        + row("Position", data(position), TIP_SUB_POSITION)
        + "</div>"
    )


def sub_list(
    lines: tuple[tuple[float, float, str, str], ...],
    editing: tuple[str, str] | None = None,
    tag: str = "",
    more: str = "",
) -> str:
    """The lines of the clip as a list. `editing`: the user types in the selected line: the text before and after the caret."""
    rows = ""
    for number, (first, last, text, state) in enumerate(lines, 1):
        selected = state == "is-selected"
        if selected and editing is not None:
            before, after = editing
            body = (
                f'<span class="sub-edit" role="textbox" tabindex="0" aria-label="Words of line {number}" data-content>'
                f'{escape(before)}<i class="caret"></i>{escape(after)}</span>'
            )
        else:
            body = data(escape(text), "sub-text")
        note = ". Its track is muted." if state == "is-off" else ""
        rows += (
            f'<li class="sub-row{" is-off" if state == "is-off" else ""}" role="option" aria-selected="{"true" if selected else "false"}" '
            f'tabindex="{"0" if selected else "-1"}" title="{clock(first)} to {clock(last)}{note}">{data(clock(first), "sub-time")}{body}</li>'
        )
    tag_html = f'<span class="kind-tag" title="From the mixed sound">{tag}</span>' if tag else ""
    tip = TIP_SUB_LINES_MIX if tag else TIP_SUB_LINES
    return (
        f'<div class="sub-head"><span class="label">Lines</span>{data(str(len(lines)), "sub-count")}{tag_html}{help_tip("Lines", tip, _sub_tip)}'
        f'<div class="sub-head-end">{more or icon_button("more", "More", attrs=OPENS_MENU)}</div></div>'
        f'<ul class="sub-list" role="listbox" aria-label="Lines">{rows}</ul>'
    )


def sub_tools(first: float, last: float, split: bool = False, join: bool = True) -> str:
    """The actions of the selected line. `split`: the caret or the playhead is between 2 words of the line."""
    cut = button("Split", "Shift+Enter", "btn--block", 'title="Split this line at the caret (Shift+Enter)"' + ("" if split else " disabled"))
    glue = button("Join", "J", "btn--block", 'title="Join with the next line (J)"' + ("" if join else " disabled"))
    remove = button("Remove", "X", "sub-remove", 'title="Remove this line (X)"')
    return (
        '<div class="sub-tools" role="toolbar" aria-label="Line">'
        f'<div class="panel-row"><span class="label">Line</span>{data(f"{clock(first)} · {last - first:.1f} s", "sub-range")}{remove}</div>'
        f'<div class="panel-row">{cut}{glue}</div></div>'
    )


def sub_job(state: str, percent: int = 0, detail: str = "") -> str:
    """The speech model or the subtitles job of the clip, in the panel.

    `state`: "none" (the model is not on the disk), "downloading", or "queued" and "running" (the job waits or runs).
    """
    if state == "none":
        return (
            '<div class="size-meter sub-job" data-state="none" role="status">'
            f'<span class="label">Model{help_tip("Model", TIP_SUB_MODEL, _sub_tip)}</span>'
            f'<div class="size-meter-figure">{data("0.6")}<small data-content>GB</small></div>'
            f'<div class="size-meter-none">{mark("info")}<span>Not downloaded</span></div></div>'
        )
    if state == "queued":
        return (
            '<div class="size-meter sub-job" data-state="queued" role="status" aria-live="polite"><span class="label">Subtitles</span>'
            f'<div class="size-meter-none">{mark("wait")}<span>Queued</span></div></div>'
        )
    label, name = ("Downloading", "Download progress") if state == "downloading" else ("Transcribing", "Subtitles progress")
    return (
        f'<div class="size-meter sub-job" data-state="{state}" role="status" aria-live="polite"><span class="label">{label}</span>'
        f'<div class="size-meter-figure">{data(f"{percent}%")}</div>'
        f'<div class="progress" role="progressbar" aria-valuenow="{percent}" aria-valuemin="0" aria-valuemax="100" aria-label="{name}">'
        f'<div class="progress-fill" style="width: {percent}%"></div></div>'
        f'<div class="size-meter-format">{data(detail)}</div></div>'
    )


# The info bars of the Subtitles panel and of Settings > Subtitles: (mark, title, tooltip, button).
SUB_BARS = {
    "download": ("error", "Download failed", TIP_SUB_DOWNLOAD_FAILED, "Retry"),
    "check": ("error", "Download failed", TIP_SUB_CHECK_FAILED, "Retry"),
    "disk": ("error", "Download failed", TIP_SUB_DISK, "Retry"),
    "failed": ("error", "Subtitles failed", TIP_SUB_FAILED, "Retry"),
    "no-speech": ("info", "No speech", TIP_SUB_NO_SPEECH, ""),
    "no-voice": ("info", "No voice track", TIP_SUB_NO_VOICE, ""),
    "empty": ("info", "No subtitles", "", ""),
    "game": ("warning", "Game running", TIP_SUB_GAME, ""),
}


# The panel is at the right edge of the window, so a tooltip in it opens to the left of its glyph.
# On a sheet and in the settings, the same parts are at the left, and the tooltip opens to the right.
_sub_tip = "help--end"


def sub_bar(kind: str, tip_cls: str | None = None) -> str:
    mark_kind, title, tip, action = SUB_BARS[kind]
    role = "alert" if mark_kind == "error" else "status"
    return infobar(mark_kind, title, tip=tip, actions=button(action) if action else "", role=role, tip_cls=_sub_tip if tip_cls is None else tip_cls)


def sub_actions(main: str, name: str = "", tip: str = "") -> str:
    """The main button of the Subtitles panel, at the bottom, with its help glyph."""
    help_html = help_tip(name, tip, "help--end help--up") if tip else ""
    return f'<div class="export-actions"><div class="action-row">{main}{help_html}</div></div>'


SUB_START = button("Start", "U", "btn--primary btn--large btn--block")
SUB_DOWNLOAD = button("Download", cls="btn--primary btn--large btn--block")
SUB_CANCEL = button("Cancel", cls="btn--large btn--block")


def sub_done_panel(
    lines: tuple[tuple[float, float, str, str], ...],
    style: str = "line",
    font: str = SUB_FONT,
    editing: tuple[str, str] | None = None,
    split: bool = False,
    tag: str = "",
    more: str = "",
) -> str:
    """The Subtitles panel of a clip with subtitles: the style, the lines, and the actions of the selected line."""
    chosen = [(first, last) for first, last, _, state in lines if state == "is-selected"]
    last_line = bool(lines) and lines[-1][3] == "is-selected"
    line_tools = sub_tools(*chosen[0], split=split, join=not last_line) if chosen else ""
    return sub_style(style, font=font) + sub_list(lines, editing, tag, more) + line_tools


FLICK = dict(
    clip_title="Flick",
    meta="Valorant · Wed 2 Dec, 20:31 · 0:30 · 1600 x 900 · 60 fps",
    clip_badge=badge("18.2", "20 MB"),
    scene="valorant footage--hud",
    file="Valorant 2026-12-02 20-31-33.mp4",
    length="30.0 s",
    length_title="Selection: 0:00.0 to 0:30.0",
)

# The line at the playhead of the mockups: line 4, and the current word is `one`.
FLICK_AT = 10.1
FLICK_LINE = 4


def subtitles_editor(
    title: str,
    panel: str,
    lines: tuple[tuple[float, float, str, str], ...] = (),
    stage: str = "",
    tab: str = "Subtitles",
    crop: str = "Full",
    extra: str = "",
    queue: str = "",
    view: str = "auto",
) -> str:
    """The editor of the clip `Flick` in one state of section 18. `lines`: the subtitle lane. `view`: the state of the top bar."""
    return editor(
        title,
        time=f"<b>{clock(FLICK_AT)}</b> / 0:30.0",
        line=timeline(30, "valorant", 0, 30, FLICK_AT, subs=lines),
        panel=panel_tabs(tab) + panel,
        panel_label=tab,
        tool_row=tools(crop=crop, undo=bool(lines)),
        stage=stage,
        extra=extra,
        queue=queue or QUEUE_IDLE,
        copy=copy_button("save" if lines else "original"),
        top=buffer_topbar("library", view),
        **FLICK,
    )


def flick_words(style: str) -> tuple[list[str], int]:
    """What the picture shows at the playhead: the whole line, or the group of 3 words with the current word."""
    return (["he", "is", "one"], 2) if style == "pop" else (["he is low, he is one shot"], -1)


def editor_subtitles() -> str:
    """Subtitles in the style Line. The line at the playhead is selected: its bar, its row in the list, its actions."""
    lines = sub_states(FLICK_LINES, FLICK_LINE)
    words, _ = flick_words("line")
    return subtitles_editor("Editor, subtitles, Line", sub_done_panel(lines), lines, video_subs(words))


def editor_subtitles_pop() -> str:
    """The style Word pop: 3 large words, and the current word has the highlight color. The font is Impact."""
    lines = sub_states(FLICK_LINES, FLICK_LINE)
    words, now = flick_words("pop")
    stage = video_subs(words, "pop", now=now, font="Impact", state="is-selected")
    return subtitles_editor("Editor, subtitles, Word pop", sub_done_panel(lines, "pop", "Impact"), lines, stage)


def editor_subtitles_crop() -> str:
    """Word pop with the 9:16 crop: the export picture is narrow, so 1 word shows at a time."""
    lines = sub_states(FLICK_LINES, FLICK_LINE)
    stage = crop_frame(0.5, "506 x 900") + video_subs(["one"], "pop", now=0, font="Impact")
    return subtitles_editor("Editor, subtitles, Word pop and crop 9:16", sub_done_panel(lines, "pop", "Impact"), lines, stage, crop="9:16")


def editor_subtitles_edit() -> str:
    """The user types in line 4. The caret is between 2 words, so Split is on."""
    lines = sub_states(FLICK_LINES, FLICK_LINE)
    words, _ = flick_words("line")
    panel = sub_done_panel(lines, editing=("he is low,", " he is one shot"), split=True)
    return subtitles_editor("Editor, subtitles, a line in edit", panel, lines, video_subs(words, state="is-selected"))


def editor_subtitles_font() -> str:
    """The open font list. The pointer is on Impact, and the picture shows that font at once."""
    lines = sub_states(FLICK_LINES, FLICK_LINE)
    words, _ = flick_words("line")
    fonts = f'<div class="mock-menu" style="top: 186px; right: 16px">{font_menu(SUB_FONT, "Impact")}</div>'
    return subtitles_editor("Editor, subtitles, font list", sub_done_panel(lines), lines, video_subs(words, font="Impact"), extra=fonts)


def editor_subtitles_menu() -> str:
    """The More menu of the Subtitles panel: Reset style and Remove subtitles."""
    lines = sub_states(FLICK_LINES, FLICK_LINE)
    words, _ = flick_words("line")
    open_more = icon_button("more", "More", attrs=OPENS_MENU + ' aria-expanded="true"')
    more_menu = f'<div class="mock-menu" style="top: 340px; right: 16px">{menu(SUBTITLE_MENU, aria="Subtitles")}</div>'
    return subtitles_editor("Editor, subtitles, More menu", sub_done_panel(lines, more=open_more), lines, video_subs(words), extra=more_menu)


def editor_subtitles_keys() -> str:
    """The Keys list of the editor with the keys of the subtitles."""
    lines = sub_states(FLICK_LINES, FLICK_LINE)
    words, _ = flick_words("line")
    return subtitles_editor("Editor, subtitles, keys", sub_done_panel(lines), lines, video_subs(words), extra=keys_list(SUBTITLE_KEYS))


def editor_subtitles_export() -> str:
    """The tab Export of a clip with subtitles: the subtitles are an edit, so Save is the primary action."""
    lines = sub_states(FLICK_LINES)
    words, _ = flick_words("line")
    panel = version_targets(("18.2", "18.2", "18.2"), "20 MB") + size_meter("18.2", "20 MB", 91, "1600 x 900 · 60 fps · 30.0 s") + version_actions("save")
    return subtitles_editor("Editor, subtitles, Export tab", panel, lines, video_subs(words), tab="Export")


def editor_subtitles_empty() -> str:
    """The tab Subtitles of a clip with no subtitles. The model is on the disk."""
    panel = sub_bar("empty") + sub_actions(SUB_START, "Start", TIP_SUB_START)
    return subtitles_editor("Editor, subtitles, none yet", panel)


def editor_subtitles_model() -> str:
    """The first use: the speech model is not on the disk. Download shows its size before a click."""
    panel = sub_job("none") + sub_actions(SUB_DOWNLOAD, "Download", TIP_SUB_DOWNLOAD)
    return subtitles_editor("Editor, subtitles, model not downloaded", panel)


def editor_subtitles_download() -> str:
    """The download of the model runs. The editor is not locked."""
    panel = sub_job("downloading", 35, "212/602 MB") + sub_actions(SUB_CANCEL)
    return subtitles_editor("Editor, subtitles, download in progress", panel)


def editor_subtitles_failed() -> str:
    """The download failed: the info bar with Retry. No file stays on the disk."""
    panel = sub_job("none") + sub_bar("download") + sub_actions(SUB_DOWNLOAD, "Download", TIP_SUB_DOWNLOAD)
    return subtitles_editor("Editor, subtitles, download failed", panel)


def editor_subtitles_running() -> str:
    """The subtitles job of this clip runs. It is a job of the queue, and the editor is not locked."""
    panel = sub_job("running", 62, "18.6/30.0 s · Mic · Discord") + sub_actions(SUB_CANCEL)
    return subtitles_editor("Editor, subtitles, transcription in progress", panel, queue=queue_button(running=1, percent=62))


def editor_subtitles_none() -> str:
    """The model found no speech in the voice tracks."""
    panel = sub_bar("no-speech") + sub_actions(SUB_START, "Start", TIP_SUB_START)
    return subtitles_editor("Editor, subtitles, no speech found", panel)


def editor_subtitles_mix() -> str:
    """An old clip with one Mix track: the subtitles come from the mixed sound, and the tag Mix says so. The line has 2 rows."""
    lines = sub_states(WIDOW_LINES, 3)
    rows = ["they have no shields left, push now, push with me on the left side"]
    return editor(
        "Editor, subtitles of an old clip with one Mix lane",
        clip_title="Widow 4k",
        meta="Overwatch 2 · Wed 2 Dec, 22:10 · 0:30 · 1600 x 900 · 60 fps",
        clip_badge=badge("18.8", "20 MB"),
        scene="overwatch footage--hud",
        time="<b>0:11.3</b> / 0:30.0",
        length="30.0 s",
        length_title="Selection: 0:00.0 to 0:30.0",
        file="Overwatch 2 2026-12-02 22-10-17.mp4",
        line=timeline(30, "overwatch", 0, 30, 11.3, tracks=[("mix", 0, False)], subs=lines, subs_tag="Mix"),
        panel=panel_tabs("Subtitles") + sub_done_panel(lines, tag="Mix"),
        panel_label="Subtitles",
        tool_row=tools(),
        stage=video_subs(rows, height=418),
        queue=QUEUE_IDLE,
        copy=copy_button("save"),
        top=buffer_topbar("library", "auto"),
    )


def editor_subtitles_advanced() -> str:
    """The highest export panel with the 2 tabs: Advanced on, Custom, Smooth, an info bar and the 3 buttons. It still fits."""
    lines = sub_states(FLICK_LINES)
    words, _ = flick_words("line")
    return editor(
        "Editor, subtitles, the highest export panel",
        line=timeline(30, "valorant", 4, 24, 11.3, subs=lines),
        panel=panel_tabs("Export") + save_advanced_panel(label=False),
        tool_row=tools(),
        stage=video_subs(words),
        queue=QUEUE_IDLE,
        status_html=recorder_status(STATUS_100),
        copy=copy_button("save"),
        **{**CLUTCH, "clip_badge": badge("47.5", "50 MB", edited=True)},
    )


def font_menu(selected: str, active: str = "") -> str:
    """The list of the Font select: the default font, then each font family of Windows by name. The list scrolls."""

    def item(name: str) -> str:
        checked = ' aria-checked="true"' if name == selected else ""
        end = ico("check") if name == selected else ""
        return f'<div class="menu-item{" is-active" if name == active else ""}" role="menuitemradio" tabindex="-1"{checked}>{data(name)}{end}</div>'

    rows = item(SUB_FONT) + '<div class="menu-separator" role="separator"></div>' + "".join(item(name) for name in SUB_FONTS)
    return f'<div class="menu menu--list" role="menu" aria-label="Font">{rows}</div>'


# ---- Settings > Subtitles.


def sub_setting(name: str, tip: str, control: str, attrs: str = "", tip_open: bool = False) -> str:
    """A settings row as setting(), with attributes for the row."""
    return (
        f'<div class="setting"{" " + attrs if attrs else ""}><div class="setting-name"><span>{name}</span>{help_tip(name, tip, is_open=tip_open)}</div>'
        f'<div class="setting-control">{control}</div></div>'
    )


def model_row(state: str, percent: int = 0) -> str:
    """The row Model. `state`: "none", "downloading", "failed" or "ready"."""
    if state == "downloading":
        control = (
            f'<div class="progress model-progress" role="progressbar" aria-label="Download progress" aria-valuenow="{percent}" aria-valuemin="0" aria-valuemax="100">'
            f'<div class="progress-fill" style="width: {percent}%"></div></div>{data("212/602 MB")}{button("Cancel")}'
        )
    elif state == "ready":
        control = mark("ok") + data("602 MB") + button("Remove")
    else:
        control = data("0.6 GB") + button("Download")
    tip = TIP_SUB_MODEL_READY if state == "ready" else TIP_SUB_MODEL_NONE
    return sub_setting("Model", tip, control, f'data-model="{state}"')


def subtitle_rows(model: str = "none", auto: bool = False, percent: int = 0, tip: str = "") -> str:
    """The 2 rows of Settings > Subtitles. `tip`: "auto" opens the tooltip of Auto subtitles."""
    ready = model == "ready"
    return (
        sub_setting(
            "Auto subtitles",
            TIP_AUTO_SUBS if ready else TIP_AUTO_SUBS_OFF,
            switch("Auto subtitles", auto and ready, disabled=not ready),
            'data-auto-subtitles',
            tip_open=tip == "auto",
        )
        + model_row(model, percent)
        + (sub_bar("download", "") if model == "failed" else "")
    )


def subtitles_view(title: str, rows: str, **more) -> str:
    more.setdefault("queue", QUEUE_IDLE)
    return settings("Subtitles", rows, title=title, top=buffer_topbar("settings", "auto"), sections=SUB_SECTIONS, **more)


def settings_subtitles() -> str:
    """The default: no model on the disk. Auto subtitles is off, and it is disabled until the model is ready."""
    return subtitles_view("Settings, Subtitles", subtitle_rows(tip="auto"))


def settings_subtitles_download() -> str:
    """The download of the model runs."""
    return subtitles_view("Settings, Subtitles, download in progress", subtitle_rows("downloading", percent=35))


def settings_subtitles_failed() -> str:
    """The download failed: the info bar below the row Model."""
    return subtitles_view("Settings, Subtitles, download failed", subtitle_rows("failed"))


def settings_subtitles_ready() -> str:
    """The model is on the disk, and Auto subtitles is on."""
    return subtitles_view("Settings, Subtitles, model ready", subtitle_rows("ready", auto=True, tip="auto"))


# ---- The queue with subtitles jobs.


def subtitles_job(name: str, state: str, percent: int = 0, auto: bool = False, lines: int = 0, cls: str = "") -> str:
    """One subtitles job of the queue. `auto`: fn8 added it after a save (Auto subtitles). `lines`: the result of a done job, 0 for no speech."""
    icon, mark_cls, word, spoken = JOB_STATES[state]
    target_name = "Auto subtitles" if auto else "Subtitles"
    label = f"{name}, {target_name}, {spoken}"
    mark_html = f'<span class="mark{mark_cls}" role="img" aria-label="{word}">{ico(icon)}</span>'
    name_html = data(name, "job-name")
    cancel = (
        f'<button class="icon-btn icon-btn--quiet job-cancel" type="button" aria-label="Cancel {escape(name)}" title="Cancel (Del)">{ico("cross")}</button>'
    )
    retry = button("Retry", attrs='title="Retry (R)"')
    if state == "running":
        label += f", {percent}%"
        end = (
            f'<div class="progress" role="progressbar" aria-label="Subtitles progress" aria-valuenow="{percent}" aria-valuemin="0" aria-valuemax="100">'
            f'<div class="progress-fill" style="width: {percent}%"></div></div>{data(f"{percent}%", "job-percent")}{cancel}'
        )
    elif state == "queued":
        end = f'<span class="job-state">Queued</span>{cancel}'
    elif state == "done":
        name_html = f'<button class="job-name" type="button" title="Edit (Enter)" data-content>{escape(name)}</button>'
        end = data(f"{lines} lines", "job-state") if lines else '<span class="job-state">No speech</span>'
    elif state == "failed":
        end = f'<span class="job-error" title="{TIP_SUB_FAILED}">Subtitles failed</span>{retry}'
    else:
        end = f'<span class="job-state">Cancelled</span>{retry}'
    return (
        f'<li class="job{" " + cls if cls else ""}" data-state="{state}" data-kind="subtitles" aria-label="{escape(label)}">{mark_html}{name_html}'
        f'{data(target_name, "job-target")}<div class="job-end">{end}</div></li>'
    )


SUBTITLE_JOBS = [
    subtitles_job("Flick", "running", percent=62),
    job("Ace on Mirage", "Fit 20 MB", "queued", kind="save"),
    subtitles_job("Valorant · 21:12", "queued", auto=True),
    subtitles_job("Ceiling shot", "queued", auto=True, cls="job--last"),
    subtitles_job("Clutch 1v3 on Ascent", "done", auto=True, lines=7),
    subtitles_job("Double save", "done", auto=True),
]


def export_queue_subtitles() -> str:
    """Subtitles jobs in the queue: a job from the editor runs, 2 automatic jobs wait behind an export, and 2 are done."""
    return library(
        "Export queue, subtitles jobs",
        overlay=queue_panel(SUBTITLE_JOBS),
        queue=queue_button(running=1, queued=3, percent=62, is_open=True),
        top=buffer_topbar("library", "auto"),
    )


def components_subtitles() -> str:
    """Each state of section 18 on one sheet."""
    global _sub_tip
    _sub_tip = ""
    try:
        return subtitles_sheet()
    finally:
        _sub_tip = "help--end"


def subtitles_sheet() -> str:
    """The content of the sheet. A tooltip opens to the right of its glyph."""

    def picture(label: str, content: str, crop: bool = False) -> str:
        return specimen(label, stage_specimen((crop_frame(0.5, "506 x 900") if crop else "") + content))

    def lane_only(lines: tuple, tag: str = "") -> str:
        return f'<div class="timeline timeline--subs" style="--seconds: 30">{sub_lane(lines, tag, 30)}</div>'

    def panel_part(label: str, content: str) -> str:
        return specimen(label, content, "specimen--panel")

    def bar_part(label: str, kind: str) -> str:
        return specimen(label, sub_bar(kind), "specimen--panel")

    def setting_part(label: str, content: str, room: int = 0) -> str:
        return specimen(label, f'<div style="width: 440px; padding-bottom: {room}px">{content}</div>')

    def on(words: list[str], style: str = "line", size: str = "M", now: int = -1, **more) -> str:
        """Subtitles on the small picture of a specimen: it is 178 px high."""
        return video_subs(words, style, size, now, height=178, **more)

    line = ["he is low, he is one shot"]
    long_line = ["they have no shields left, push now, push with me on the left side"]
    pop = ["he", "is", "one"]
    lines = sub_states(FLICK_LINES, FLICK_LINE)
    muted = sub_states(FLICK_LINES, FLICK_LINE, muted=("mic",))
    job_list = f'<section class="queue" role="dialog" aria-label="Queue" style="position: static"><ul class="job-list" aria-label="Exports">{"".join(SUBTITLE_JOBS)}'
    job_list += subtitles_job("Widow 4k", "failed") + subtitles_job("Flick", "cancelled") + "</ul></section>"
    body = (
        doc("h1", "fn8 v2 components: subtitles")
        + doc(
            "p",
            "fn8 makes subtitles from the Mic and Discord tracks with a speech model on this PC, and the export burns them into the picture. "
            "The colors of the subtitles are content of the video: the picture and the color swatches are the only places with a hue. "
            'Add "#light" to the address for the light theme.',
            "sheet-lead",
        )
        + doc("h2", "On the picture, style Line: 1 or 2 rows at the bottom, sizes S, M and L")
        + row(
            picture("S: 4% of the picture height", on(line, size="S")),
            picture("M: 5.5% (the default)", on(line)),
            picture("L: 7%", on(line, size="L")),
            picture("A long line: 2 rows, and the block grows up", on(long_line)),
        )
        + doc("h2", "On the picture, style Word pop: 1 to 3 large words, and the current word has the highlight color")
        + row(
            picture("S: 8% of the picture height", on(pop, "pop", "S", 2)),
            picture("M: 11% (the default)", on(pop, "pop", "M", 2)),
            picture("L: 14%", on(pop, "pop", "L", 2)),
            picture("Crop 9:16: 1 word fits", on(["one"], "pop", "M", 0), crop=True),
        )
        + doc("h2", "Color, highlight, font and position")
        + row(
            picture("Text Yellow, highlight Cyan, font Impact", on(pop, "pop", "M", 2, color="#FFE600", highlight="#33E0FF", font="Impact")),
            picture("Text Pink, font Segoe UI", on(line, color="#FF5CCD", font="Segoe UI")),
            picture("A drag moved the block to the top: 50% · 14%", on(line, top=14, state="is-selected")),
            picture("A dark text color gets a white edge", on(line, color="#202020", state="is-dark")),
        )
        + doc("h2", "Timeline: the subtitle lane has one bar for each line")
        + row(specimen("Line 4 is selected: a frame and 2 thick ends that take a drag", lane_only(lines)))
        + row(specimen("Mic is muted: its 3 lines do not show in the export, and their bars are dashed", lane_only(muted)))
        + row(specimen("An old clip: the tag Mix", lane_only(sub_states(WIDOW_LINES), "Mix")))
        + doc("h2", "The right panel of the editor has 2 tabs: the key U changes the tab")
        + row(
            panel_part("Export shows", f'<div style="padding: 12px 16px 0">{panel_tabs("Export")}</div>'),
            panel_part("Subtitles shows", f'<div style="padding: 12px 16px 0">{panel_tabs("Subtitles")}</div>'),
        )
        + doc("h2", "Style: the swatches and the picture are the only places with a hue")
        + row(
            panel_part("Line (the default values): Highlight is off", sub_style()),
            panel_part("Word pop, size L, font Impact, text Yellow, highlight Cyan", sub_style("pop", "L", "Impact", "#FFE600", "#33E0FF")),
            panel_part("A color from the hex field: no swatch is checked", sub_style("pop", color="#B0FF00", position="50% · 14%")),
        )
        + row(
            panel_part("The font of the clip is not on this PC: a warning mark, and the picture uses Cascadia Mono", sub_style(font="Bebas Neue", font_missing=True)),
        )
        + doc("h2", "Lines: the list, a line in edit, and the actions of the selected line")
        + row(
            panel_part("Line 4 is selected", sub_list(lines) + sub_tools(9.0, 10.8)),
            panel_part("The user types, and the caret is between 2 words: Split is on", sub_list(lines, ("he is low,", " he is one shot")) + sub_tools(9.0, 10.8, split=True)),
            panel_part("Mic is muted: its lines have a line through them", sub_list(muted, tag="") + sub_tools(9.0, 10.8)),
        )
        + row(
            panel_part("The last line is selected: Join is off", sub_list(sub_states(WIDOW_LINES, 8), tag="Mix") + sub_tools(25.5, 27.0, join=False)),
            specimen("More menu of the panel", menu(SUBTITLE_MENU, aria="Subtitles")),
            specimen("Font list", font_menu(SUB_FONT, "Impact")),
        )
        + doc("h2", "The model and the job, in the panel")
        + row(
            panel_part("No subtitles yet, the model is ready", sub_bar("empty") + sub_actions(SUB_START, "Start", TIP_SUB_START)),
            panel_part("No subtitles yet, an old clip: the tooltip of Start names the mixed sound", sub_bar("empty") + sub_actions(SUB_START, "Start", TIP_SUB_START_MIX)),
        )
        + row(
            panel_part("The model is not on the disk", sub_job("none") + sub_actions(SUB_DOWNLOAD, "Download", TIP_SUB_DOWNLOAD)),
            panel_part("The download runs", sub_job("downloading", 35, "212/602 MB") + sub_actions(SUB_CANCEL)),
        )
        + row(
            panel_part("The job waits in the queue", sub_job("queued") + sub_actions(SUB_CANCEL)),
            panel_part("The job runs", sub_job("running", 62, "18.6/30.0 s · Mic · Discord") + sub_actions(SUB_CANCEL)),
            panel_part("The job runs on an old clip", sub_job("running", 62, "18.6/30.0 s · Mix") + sub_actions(SUB_CANCEL)),
        )
        + doc("h2", "Info bars of the panel")
        + row(
            bar_part("No network", "download"),
            bar_part("The file did not pass the SHA-256 check", "check"),
            bar_part("The disk is full", "disk"),
            bar_part("The model stopped", "failed"),
        )
        + row(
            bar_part("No speech in the voice tracks", "no-speech"),
            bar_part("A clip with only a Game track", "no-voice"),
            bar_part("A game records while a job from the editor runs", "game"),
        )
        + doc("h2", "Settings > Subtitles")
        + row(
            setting_part("No model: Auto subtitles is disabled", subtitle_rows()),
            setting_part("The download runs", subtitle_rows("downloading", percent=35)),
        )
        + row(
            setting_part("The download failed", subtitle_rows("failed")),
            setting_part("The model is ready, Auto subtitles is on", subtitle_rows("ready", auto=True)),
        )
        + doc("h2", "Queue: a subtitles job has the target Subtitles or Auto subtitles")
        + row(job_list)
        + doc("h2", "Snackbars and keys")
        + row(
            specimen("A job from the editor is done, and the editor shows a different clip", snackbar("check", "Subtitles ready", actions=data("Flick") + button("Edit"))),
            specimen("Remove of the model, Undo for 8 s", snackbar("", "Model removed", actions=button("Undo", "Ctrl+Z"))),
            specimen("Keys: editor", keys_list(SUBTITLE_KEYS)),
        )
    )
    return page("Components: subtitles", body, sheet=True)


# ---------------------------------------------------------------- log export (section 19, WP-D14)

# Settings > App gets 2 rows. Last F8: the last press of the save key and its result. Logs: the log folder,
# Open and Export. The styles of this section are at the end of components.css.
# Each path, name, time and size below is invented: build.py reads no log, no folder and no clock. The user is Sam.

LOG_FOLDER = "C:\\Users\\Sam\\AppData\\Local\\fn8\\logs"
LOG_FOLDER_LONG = "E:\\Shared PCs\\Living room\\Sam\\AppData\\Local\\fn8\\logs"
LOG_CONFIG = "C:\\Users\\Sam\\AppData\\Roaming\\fn8\\config.toml"
LOG_ZIP = "fn8-logs-2026-12-07-213004.zip"
LOG_ZIP_SIZE = "184 kB"
PRESS_TIME = "21:28:41"

PATH_LIMIT = 48  # the characters of the log folder that the row shows
PATH_HEAD = 15  # the characters that stay at the start of a longer path. The other 32 stay at the end.

TIP_LOGS = "fn8 replaces your user name and PC name in the zip, but game and app names stay."
TITLE_LOG_OPEN = "Open the log folder"
TITLE_LOG_EXPORT = "Zip the logs to Downloads and copy the zip"
TITLE_LOG_FOLDER = "Show the zip in Downloads"

# state: (mark, word, tooltip). A state with a mark shows the time of the press.
PRESSES = {
    "none": ("", "None", "fn8 saw no press since it started, and it cannot see the key if the game runs as administrator."),
    "saving": ("wait", "Saving", "fn8 saw the key and writes the clip now."),
    "saved": ("ok", "Saved", "fn8 saw the key and saved a clip."),
    "buffer-off": ("fail", "Buffer off", "fn8 saw the key, but the buffer was off, so there was nothing to save."),
    "save-failed": ("fail", "Save failed", "fn8 saw the key, but it could not write the clip, and the logs have the reason."),
    "no-frames": ("fail", "No frames", "fn8 saw the key, but the buffer had no frames, so set the game to borderless mode."),
    "test": ("info", "Test", "fn8 saw the key during the key test, so it saved no clip."),
    "not-running": ("", "Not running", "The recorder is not running, so fn8 cannot see the key."),
}

# reason: (title of the info bar, tooltip). The tooltip of "other" is the error text of the command: this one is invented.
LOG_FAILURES = {
    "disk-full": ("Disk full", "The disk of the Downloads folder is full, so make room and try again."),
    "no-access": ("No access", "fn8 cannot write to the Downloads folder, so check that the folder exists."),
    "other": ("Export failed", "The process cannot access the file because it is being used by another process."),
}


def short_path(path: str) -> str:
    """The log folder as the row shows it: whole up to PATH_LIMIT characters, else its start, "…" and its end."""
    if len(path) <= PATH_LIMIT:
        return path
    return path[:PATH_HEAD] + "…" + path[len(path) - (PATH_LIMIT - PATH_HEAD - 1) :]


def path_cell(path: str) -> str:
    """The path of the row Logs. The title has the whole path, and a screen reader reads the whole path."""
    short = short_path(path)
    if short == path:
        return f'<span class="path" title="{path}" data-content>{path}</span>'
    return f'<span class="path" title="{path}" data-content><span aria-hidden="true">{short}</span><span class="visually-hidden">{path}</span></span>'


def press_row(state: str = "saved", key: str = "F8", tip_open: bool = False) -> str:
    """The row Last F8. `key`: the name of the save key, as in the info bar "F8 works"."""
    kind, word, tip = PRESSES[state]
    control = (mark(kind) if kind else "") + f"<span>{word}</span>" + (data(PRESS_TIME, "dim") if kind else "")
    return sub_setting(f"Last {key}", tip, control, f'data-press="{state}"', tip_open=tip_open)


def logs_row(state: str = "idle", path: str = LOG_FOLDER, tip_open: bool = False) -> str:
    """The row Logs. `state`: "idle" or "running" (the zip is in work)."""
    running = state == "running"
    busy = ' aria-busy="true" aria-disabled="true"' if running else ""
    control = (
        path_cell(path)
        + button("Open", attrs=f'aria-label="Open log folder" title="{TITLE_LOG_OPEN}"')
        + button("Exporting" if running else "Export", cls="log-export", attrs=f'aria-label="Export logs" title="{TITLE_LOG_EXPORT}"{busy}')
    )
    return sub_setting("Logs", TIP_LOGS, control, f'data-logs="{state}"', tip_open=tip_open)


def logs_bar(reason: str) -> str:
    """The info bar below the row Logs after an export that failed."""
    title, tip = LOG_FAILURES[reason]
    return infobar("error", title, tip=tip, actions=button("Retry"))


def logs_snackbar(copied: bool = True) -> str:
    """The export is done. `copied`: the zip is on the clipboard too."""
    keys = f'<span class="snackbar-keys">{kbd("Ctrl", "V")}</span>' if copied else ""
    result = data(f"{LOG_ZIP} · {LOG_ZIP_SIZE}") + keys + button("Folder", attrs=f'title="{TITLE_LOG_FOLDER}"')
    return snackbar("check", "Copied" if copied else "Saved", actions=result)


def app_rows(press: str = "saved", logs: str = "idle", path: str = LOG_FOLDER, tip: str = "", failure: str = "") -> str:
    """The section App as it is now, with the 2 new rows after Config. `tip`: the row whose tooltip is open, "press" or "logs"."""
    return (
        setting("Startup", "fn8 starts in the tray with Windows and opens no window.", switch("Startup", True))
        + setting("Theme", "Dark is black and light is white.", select("Dark", "Theme"))
        + setting("Motion", "Short moves when a state changes, and Windows reduced motion turns them off.", switch("Motion", True))
        + setting("Config", "A change applies at once, and fn8 keeps the comments in the file.", data(LOG_CONFIG, "path") + button("Open"))
        + press_row(press, tip_open=tip == "press")
        + logs_row(logs, path, tip_open=tip == "logs")
        + (logs_bar(failure) if failure else "")
        + setting("Version", "The installed version and its git commit.", data("0.1.0 · 3f9c2ab") + button("Check"))
        + setting("Online check", "Looks for new fn8 releases on GitHub.", switch("Online check", True))
    )


def logs_view(title: str, extra: str = "", **rows) -> str:
    """Settings > App while a game records: the case of the owner ("clipping doesn't work despite the buffering being on")."""
    return settings("App", app_rows(**rows), title=title, top=buffer_topbar("settings", "game"), sections=SUB_SECTIONS, queue=QUEUE_IDLE, extra=extra)


def settings_app_logs() -> str:
    """The 2 new rows at rest. The tooltip of Logs is open: it has the privacy rule."""
    return logs_view("Settings, App, Logs", tip="logs")


def settings_app_logs_running() -> str:
    """The export runs: the button reads Exporting."""
    return logs_view("Settings, App, Logs, export in progress", logs="running")


def settings_app_logs_done() -> str:
    """The export is done: the zip is in Downloads and on the clipboard."""
    return logs_view("Settings, App, Logs, export done", extra=logs_snackbar())


def settings_app_logs_failed() -> str:
    """The export failed: the info bar below the row has the reason and Retry."""
    return logs_view("Settings, App, Logs, export failed", failure="disk-full")


def settings_app_logs_press() -> str:
    """The buffer is on, and fn8 saw no press of the save key. The tooltip of Last F8 is open."""
    return logs_view("Settings, App, no key press", press="none", tip="press")


def components_logs() -> str:
    """Each state of section 19 on one sheet."""

    def rows(label: str, content: str, room: int = 0) -> str:
        return specimen(label, f'<div style="width: 640px; padding-bottom: {room}px">{content}</div>')

    def press(label: str, state: str) -> str:
        return specimen(label, f'<div style="width: 440px; padding-bottom: 56px">{press_row(state, tip_open=True)}</div>')

    body = (
        doc("h1", "fn8 v2 components: log export")
        + doc(
            "p",
            "Settings > App gets 2 rows. Last F8 shows the last press of the save key and its result. Logs shows the log folder, "
            'opens it, and makes one zip in Downloads that is also on the clipboard. Add "#light" to the address for the light theme.',
            "sheet-lead",
        )
        + doc("h2", "The row Logs")
        + row(rows("At rest", logs_row()))
        + row(rows("The export runs: Exporting has the width of Export, so the path does not move", logs_row("running")))
        + row(rows("A path of more than 48 characters: the first 15, then the last 32. The title has the whole path.", logs_row(path=LOG_FOLDER_LONG)))
        + row(rows("The tooltip has the privacy rule", logs_row(tip_open=True), 56))
        + doc("h2", "The export is done: a snackbar")
        + row(
            specimen("The zip is in Downloads and on the clipboard", logs_snackbar()),
            specimen("The zip is in Downloads, and the clipboard did not take it", logs_snackbar(copied=False)),
        )
        + doc("h2", "The export failed: an info bar below the row")
        + row(rows("The disk is full", logs_bar("disk-full")))
        + row(rows("The Downloads folder is missing, or fn8 cannot write to it", logs_bar("no-access")))
        + row(rows("Each other error: the tooltip is the error text", logs_bar("other")))
        + doc("h2", "The row Last F8: each result, with its tooltip")
        + row(press("No press since the recorder started", "none"), press("The save runs", "saving"))
        + row(press("A clip was saved", "saved"), press("The buffer was off", "buffer-off"))
        + row(press("The save failed", "save-failed"), press("The buffer had no frames", "no-frames"))
        + row(press("A press during the key test of Settings > Save", "test"), press("The recorder does not run", "not-running"))
    )
    return page("Components: log export", body, sheet=True)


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
    "buffer-game": ("Buffer: a game records", "The name of the game, and Auto stays selected", buffer_game),
    "buffer-desktop": ("Buffer: the desktop records", "The tag Desktop in the place of the game", buffer_desktop),
    "buffer-off": ("Buffer: Off", "Off while a game runs", buffer_off),
    "buffer-on": ("Buffer: On", "On with no game: the desktop records", buffer_on),
    "settings-capture-desktop": ("Settings: Capture, Desktop on", "The buffer records the desktop at once", settings_capture_desktop),
    "components-buffer": ("Components: the buffer follows the games", "Each state of the top bar, each click, the row Desktop", components_buffer),
    "tray-auto": ("Tray icons: Auto", "A proposal: a 5th icon for the state Auto", tray_auto),
    "editor-subtitles": ("Editor: subtitles, Line", "The subtitle lane, the tab Subtitles, the style and the lines", editor_subtitles),
    "editor-subtitles-pop": ("Editor: subtitles, Word pop", "3 large words, the highlight color, the font Impact", editor_subtitles_pop),
    "editor-subtitles-crop": ("Editor: subtitles, Word pop and crop 9:16", "1 word fits the narrow picture", editor_subtitles_crop),
    "editor-subtitles-edit": ("Editor: subtitles, a line in edit", "The caret in the words, Split, Join and Remove", editor_subtitles_edit),
    "editor-subtitles-font": ("Editor: subtitles, font list", "The fonts of Windows by name, with the result on the picture", editor_subtitles_font),
    "editor-subtitles-menu": ("Editor: subtitles, More menu", "Reset style and Remove subtitles", editor_subtitles_menu),
    "editor-subtitles-keys": ("Editor: subtitles, keys", "U, Up/Down, Enter, Shift+Enter and J", editor_subtitles_keys),
    "editor-subtitles-export": ("Editor: subtitles, Export tab", "The subtitles are an edit, so Save is the primary action", editor_subtitles_export),
    "editor-subtitles-advanced": ("Editor: subtitles, highest export panel", "The 2 tabs and the highest panel still fit", editor_subtitles_advanced),
    "editor-subtitles-empty": ("Editor: subtitles, none yet", "The tab Subtitles with Start", editor_subtitles_empty),
    "editor-subtitles-model": ("Editor: subtitles, model not downloaded", "The first use: 0.6 GB and Download", editor_subtitles_model),
    "editor-subtitles-download": ("Editor: subtitles, download in progress", "The percent, the bar and Cancel", editor_subtitles_download),
    "editor-subtitles-failed": ("Editor: subtitles, download failed", "The info bar with Retry", editor_subtitles_failed),
    "editor-subtitles-running": ("Editor: subtitles, transcription in progress", "The job of this clip runs in the queue", editor_subtitles_running),
    "editor-subtitles-none": ("Editor: subtitles, no speech found", "The info bar and Start", editor_subtitles_none),
    "editor-subtitles-mix": ("Editor: subtitles of an old clip", "From the Mix track, with the tag Mix, and a line of 2 rows", editor_subtitles_mix),
    "settings-subtitles": ("Settings: Subtitles", "Auto subtitles and Model, with no model on the disk", settings_subtitles),
    "settings-subtitles-download": ("Settings: Subtitles, download in progress", "The row Model shows the progress", settings_subtitles_download),
    "settings-subtitles-failed": ("Settings: Subtitles, download failed", "The info bar below the row Model", settings_subtitles_failed),
    "settings-subtitles-ready": ("Settings: Subtitles, model ready", "Auto subtitles is on, and Remove gives the space back", settings_subtitles_ready),
    "export-queue-subtitles": ("Export queue, subtitles jobs", "A job from the editor and automatic jobs", export_queue_subtitles),
    "components-subtitles": ("Components: subtitles", "Each state of the picture, the lane, the panel, the model and the job", components_subtitles),
    "settings-app-logs": ("Settings: App, Logs", "The rows Last F8 and Logs, with the privacy tooltip", settings_app_logs),
    "settings-app-logs-running": ("Settings: App, export in progress", "The button reads Exporting", settings_app_logs_running),
    "settings-app-logs-done": ("Settings: App, export done", "The snackbar: Copied, the zip, Ctrl+V and Folder", settings_app_logs_done),
    "settings-app-logs-failed": ("Settings: App, export failed", "The info bar with the reason and Retry", settings_app_logs_failed),
    "settings-app-logs-press": ("Settings: App, no key press", "The buffer is on, and fn8 saw no press", settings_app_logs_press),
    "components-logs": ("Components: log export", "Each state of the rows Logs and Last F8, the snackbars and the info bars", components_logs),
}


# ---------------------------------------------------------------- highlights (section 20, WP-D15)

# fn8 saves a clip by itself when a highlight happens in a game: a kill, a multi-kill, an ace, a clutch or the
# death of the player. It finds the highlight in its own recording. Each clip, each time and each number below
# is invented: build.py runs no detector. The styles of this section are at the end of components.css.
# The mockups show fn8 with the detectors of 2 games. Valorant comes first, Overwatch 2 after it.
# This block is after PAGES and adds its pages at its end, so that the older parts of this file do not change.

ICONS.update(
    {
        # A highlight: a diamond. A kill is solid, a death is a frame.
        "highlight": "M8 1.5 L14.5 8 L8 14.5 L1.5 8 Z",
        "highlight-off": "M8 1.5 L14.5 8 L8 14.5 L1.5 8 Z M8 4.5 L4.5 8 L8 11.5 L11.5 8 Z",
    }
)

FILE_DAY.update({"Fri 27 Nov": "2026-11-27", "Thu 26 Nov": "2026-11-26"})

TIP_SAVE_HIGHLIGHTS = "fn8 saves a clip by itself when a highlight happens in a supported game, and F8 works as before."
TIP_READS = "fn8 looks only at its own recording, so it reads no game memory and puts nothing in the game."
# One row of Settings > Highlights for each kind of highlight, with its tooltip. The value is the default of the row.
HIGHLIGHT_ROWS = {
    "Kill": ("Each kill of yours is in a clip.", False),
    "Multi-kill": ("2 or more kills in the length of 1 clip: fn8 keeps 1 clip that counts them.", True),
    "Ace": ("You kill each of the 5 enemies in one round.", True),
    "Clutch": ("You win a round as the last player of your team who is alive.", True),
    "Death": ("Your own death, so that you can see how it happened.", False),
}
# The cap has 2 tooltips. The row of the settings says where the disk space goes. The meter of the library says what the cap never takes.
TIP_HIGHLIGHT_CAP = "Over the cap, the oldest clips go to the Recycle Bin: empty it to free the disk space."
TIP_CAP_METER = "Over the cap, the oldest clips go to the Recycle Bin, but never a clip that you kept."
TIP_HIGHLIGHT_SOUND = "fn8 plays the save sound when it saves a highlight, at the volume of the section Save."
TIP_HIGHLIGHT_GAMES = "fn8 finds highlights only in these games, and each row shows if the detection works."
# Step 1 of the detector has 2 tests, and neither is a game update (the brief of WP-AC8, decision 2):
# the tooltip follows the reason (`status.highlights.lost.reason`). The mockups show `picture_shape`.
TIP_HIGHLIGHT_LOST = "fn8 reads the kill feed only in a 16:9 picture, so it saves no highlights now, but F8 works."
TIP_HIGHLIGHT_BLACK_BARS = "The picture has black bars, so fn8 cannot read the kill feed and saves no highlights, but F8 works."
TIP_CAP_LOWER = "The list is over this cap, so the next save moves its oldest clips to the Recycle Bin."
TIP_NO_HIGHLIGHTS = "fn8 saves a clip here when a highlight happens in Valorant or Overwatch 2, and F8 saves to Clips."

# The settings with the section Highlights, between Games and Subtitles.
HIGHLIGHT_SECTIONS: dict[str, str] = {}
for _name, _href in SUB_SECTIONS.items():
    HIGHLIGHT_SECTIONS[_name] = _href
    if _name == "Games":
        HIGHLIGHT_SECTIONS["Highlights"] = "settings-highlights.html"

HIGHLIGHT_LIBRARY_KEYS = [
    ("Enter", "Edit"),
    ("Space", "Select"),
    ("K", "Keep"),
    ("Ctrl+C", "Copy"),
    ("F2", "Rename"),
    ("Del", "Delete"),
    ("Ctrl+Z", "Undo"),
    ("Ctrl+A", "Select all"),
    ("/", "Search"),
    ("H", "Clips/Highlights"),
    ("Ctrl+,", "Settings"),
]

HIGHLIGHT_EDITOR_KEYS = [("N", "Next highlight"), ("Shift+N", "Previous highlight"), ("K", "Keep")]

HIGHLIGHT_CARD_MENU = [
    ("Keep", "K", "active"),
    ("Copy", "Ctrl+C", ""),
    ("Edit", "Enter", ""),
    ("Select", "Space", ""),
    ("Rename", "F2", ""),
    ("Folder", "", ""),
    None,
    ("Delete", "Del", ""),
]


def highlights_topbar(active: str, game: str = "", highlights: str = "") -> str:
    """The top bar of section 17 with the state of the highlights at the end of the recorder status.

    `game`: the game that records, or "" while fn8 waits for a game. `highlights`: "watching" (the tag HIGHLIGHTS),
    "lost" (a warning mark and the tag NO DETECTION) or "" (no sign: off, or a game with no detector).
    """
    if not game:
        return buffer_topbar(active, "auto")
    number = next(_status_numbers)
    status_id = "buffer-status" if number == 1 else f"buffer-status-{number}"
    full = f"Buffering: {game}, 30 s, 20 MB"
    sign = ""
    if highlights == "watching":
        full += ", highlights on"
        sign = '<span class="highlight-tag" data-detect="watching">Highlights</span>'
    elif highlights == "lost":
        full += ", no highlight detection"
        sign = mark("warning") + '<span class="highlight-tag" data-detect="lost">No detection</span>'
    status_html = (
        f'<div class="status" id="{status_id}" data-state="buffering" data-source="game" role="status" aria-label="{full}" title="{full}">'
        f'{ico("state-buffering")}<span class="status-text" data-content><span class="status-game">{game}</span><span> · 30 s · 20 MB</span></span>{sign}</div>'
    )
    return topbar(active, status_html=status_html, switch_html=buffer_cells("Auto", status_id))


# ---- Settings > Highlights.

# The state of the detection in one game: (mark, text of the row, title of the row).
DETECT = {
    "ready": ("", "Ready", "fn8 looks for highlights when {game} records"),
    "watching": ("ok", "Watching", "The detection works in {game} now"),
    "lost": ("warning", "No detection", "fn8 reads the kill feed of {game} only in a 16:9 picture"),
    "unsupported": ("info", "Not supported", "fn8 finds no highlights in {game}, and F8 still saves a clip"),
    "off": ("", "", "Highlights are off for {game}"),
}


def highlight_game(name: str, detect: str = "ready", tab_stop: bool = False) -> str:
    """One game of Settings > Highlights: a row of the index (.game) with the state of the detection.

    `detect`: "ready", "watching", "lost", "unsupported" (the game that records has no detector: its switch is
    off and disabled) or "off" (the user turned the game off). The game that records now has the symbol of Buffering.
    """
    kind, word, title = DETECT[detect]
    now = detect in ("watching", "lost", "unsupported")
    on = detect not in ("off", "unsupported")
    state = (mark(kind) if kind else "") + (f"<span>{word}</span>" if word else "")
    tab = "" if tab_stop else ' tabindex="-1"'
    toggle = (
        f'<button class="game-toggle" type="button" role="switch" aria-checked="{"true" if on else "false"}" aria-label="Highlights in {name}"'
        f'{tab}{" disabled" if detect == "unsupported" else ""}>{SWITCH_CELLS}</button>'
    )
    return (
        f'<li class="game highlight-game" data-detect="{detect}" aria-label="{name}, {word.lower() or "off"}" title="{title.format(game=name)}">'
        f'<span class="highlight-now">{ico("state-buffering") if now else ""}</span>'
        f'<span class="game-name" data-content>{name}</span><span class="highlight-state">{state}</span>{toggle}</li>'
    )


def highlight_game_list(rows: list[tuple[str, str]]) -> str:
    items = "".join(highlight_game(name, detect, index == 0) for index, (name, detect) in enumerate(rows))
    return f'<ul class="game-list highlight-games" aria-label="Games with highlights">{items}</ul>'


def highlight_games(rows: list[tuple[str, str]], tip_open: bool = False) -> str:
    """The head `Games` with the count of the games that have a detector, and the list."""
    supported = sum(1 for _, detect in rows if detect != "unsupported")
    head = (
        f'<div class="game-head"><div class="setting-name"><span>Games</span>{help_tip("Games", TIP_HIGHLIGHT_GAMES, is_open=tip_open)}'
        f'{data(str(supported), "game-count")}</div></div>'
    )
    return head + highlight_game_list(rows)


HIGHLIGHT_GAMES_READY = (("Valorant", "ready"), ("Overwatch 2", "ready"))


def highlights_rows(
    on: bool = True,
    kinds: dict[str, bool] | None = None,
    games: tuple[tuple[str, str], ...] = HIGHLIGHT_GAMES_READY,
    tip: str = "",
    bar: str = "",
) -> str:
    """The rows of Settings > Highlights. Off: 2 rows. `kinds`: the switch of each highlight, or the defaults.

    `tip`: the row whose tooltip is open. `bar`: an info bar below the list of the games.
    """
    main = sub_setting("Save highlights", TIP_SAVE_HIGHLIGHTS, switch("Save highlights", on), f'data-highlights="{"on" if on else "off"}"', tip_open=tip == "Save highlights")
    reads = sub_setting("Reads", TIP_READS, "<span>Own recording only</span>", tip_open=tip == "Reads")
    if not on:
        return main + reads
    kind_rows = "".join(
        sub_setting(name, text, switch(name, default if kinds is None else kinds[name]), "data-highlight-kind", tip_open=tip == name)
        for name, (text, default) in HIGHLIGHT_ROWS.items()
    )
    cap = sub_setting(
        "Cap",
        TIP_HIGHLIGHT_CAP,
        '<input class="input input--number" type="text" value="10" aria-label="Cap in GB"><span class="field-unit">GB</span>',
        tip_open=tip == "Cap",
    )
    sound = sub_setting("Sound", TIP_HIGHLIGHT_SOUND, switch("Sound", False), tip_open=tip == "Sound")
    return main + reads + kind_rows + cap + sound + highlight_games(list(games)) + bar


def highlights_view(title: str, rows: str, game: str = "", highlights: str = "") -> str:
    return settings("Highlights", rows, title=title, top=highlights_topbar("settings", game, highlights), sections=HIGHLIGHT_SECTIONS, queue=QUEUE_IDLE)


ALL_HIGHLIGHTS = {name: True for name in HIGHLIGHT_ROWS}


def lost_bar(tip_cls: str = "", tip: str = TIP_HIGHLIGHT_LOST) -> str:
    """The info bar of a game whose detection stopped. Turn off turns the game off. Step 1 has no Check update:
    no reason of the detector is a game update (the brief of WP-AC8, decision 2)."""
    return infobar(
        "warning",
        "No detection",
        "Valorant · 21:44",
        tip,
        button("Turn off"),
        role="status",
        tip_cls=tip_cls,
    )


def settings_highlights() -> str:
    """Save highlights is on, each highlight is on, and fn8 watches Valorant."""
    rows = highlights_rows(kinds=ALL_HIGHLIGHTS, games=(("Valorant", "watching"), ("Overwatch 2", "ready")))
    return highlights_view("Settings, Highlights", rows, "Valorant", "watching")


def settings_highlights_off() -> str:
    """The default: Save highlights is off. The section has 2 rows, and fn8 does no detector work."""
    return highlights_view("Settings, Highlights, off", highlights_rows(on=False, tip="Save highlights"))


def settings_highlights_first() -> str:
    """The first time that Save highlights turns on: the tooltip of Reads opens by itself. No game runs."""
    return highlights_view("Settings, Highlights, first use", highlights_rows(tip="Reads"))


def settings_highlights_unsupported() -> str:
    """A game with no detector records: its row is the first row, with Not supported and a switch that is off."""
    rows = highlights_rows(kinds=ALL_HIGHLIGHTS, games=(("Elden Ring", "unsupported"), *HIGHLIGHT_GAMES_READY))
    return highlights_view("Settings, Highlights, game with no detector", rows, "Elden Ring")


def settings_highlights_lost() -> str:
    """fn8 records Valorant and cannot find its kill banner: the row, the info bar and the top bar say so."""
    rows = highlights_rows(kinds=ALL_HIGHLIGHTS, games=(("Valorant", "lost"), ("Overwatch 2", "ready")), bar=lost_bar())
    return highlights_view("Settings, Highlights, detection lost", rows, "Valorant", "lost")


# ---- The library: the 2 lists Clips and Highlights.


def highlight_clip(label: str, game: str, time: str, size: str) -> dict:
    """One clip of the list Highlights. Its length is the clip length of the settings."""
    return clip(None, game, time, "0:30", size, highlight=label, auto=True)


# The newest 12 of 163 clips. The key of a clip in a state table is "game time".
HIGHLIGHT_DAYS = [
    (
        "Today",
        [
            highlight_clip("3 kills", "Valorant", "21:41", "18.6"),
            highlight_clip("Death", "Valorant", "21:39", "17.9"),
            highlight_clip("Kill", "Valorant", "21:36", "18.2"),
            highlight_clip("Ace", "Valorant", "21:30", "19.1"),
            highlight_clip("Clutch", "Valorant", "21:22", "18.8"),
            highlight_clip("2 kills", "Valorant", "21:15", "18.4"),
            highlight_clip("Kill", "Valorant", "21:09", "18.0"),
            highlight_clip("Death", "Valorant", "21:02", "17.7"),
        ],
    ),
    (
        "Yesterday",
        [
            highlight_clip("4 kills", "Valorant", "23:12", "19.3"),
            highlight_clip("Kill", "Overwatch 2", "22:40", "18.9"),
            highlight_clip("2 kills", "Overwatch 2", "22:31", "19.0"),
            highlight_clip("Death", "Valorant", "21:58", "17.5"),
        ],
    ),
]

# The 3 oldest of 536 clips in a list that is full: 57.3 MB. The next 5 clips push them out.
HIGHLIGHT_OLDEST = [
    ("Fri 27 Nov", [highlight_clip("Kill", "Valorant", "20:05", "19.1"), highlight_clip("Death", "Valorant", "19:58", "18.8")]),
    ("Thu 26 Nov", [highlight_clip("2 kills", "Valorant", "22:47", "19.4")]),
]

HIGHLIGHT_FOLDER = '<button class="link path" type="button" aria-label="Open folder" title="Open folder" data-content>C:\\Users\\Sam\\Videos\\fn8\\Highlights</button>'


def list_tabs(current: str, clips: int, highlights: int) -> str:
    """The 2 lists of the library, at the top of the sidebar. The key H changes the list."""
    tabs = "".join(
        f'<button class="list-tab" type="button" role="tab" aria-selected="{"true" if name == current else "false"}" title="{name} (H)">'
        f'{name}{data(str(count), "nav-count")}</button>'
        for name, count in (("Clips", clips), ("Highlights", highlights))
    )
    return f'<div class="list-tabs" role="tablist" aria-label="Lists">{tabs}</div>'


def cap_meter(used: str, percent: int) -> str:
    """The cap of the list Highlights, in the place of the storage. `used`: GB of the cap of 10 GB."""
    return (
        f'<div class="storage cap-meter"><span class="label">Cap{help_tip("Cap", TIP_CAP_METER, "help--up")}</span>'
        f'{data(f"{used}/10 GB")}'
        f'<div class="progress" role="progressbar" aria-label="Highlights" aria-valuenow="{percent}" aria-valuemin="0" aria-valuemax="100">'
        f'<div class="progress-fill" style="width: {percent}%"></div></div></div>'
    )


def highlights_sidebar(tab: str, clips: int, highlights: int, games: list[tuple[str, int]], meter: tuple[str, int]) -> str:
    rows = [("All games", highlights if tab == "Highlights" else clips)] + games
    items = "".join(
        f'<li><a class="nav-item" href="library.html"{CURRENT if name == "All games" else ""}>'
        f'{data(name) if name != "All games" else "<span>All games</span>"}{data(str(count), "nav-count")}</a></li>'
        for name, count in rows
    )
    end = cap_meter(*meter) if tab == "Highlights" else storage(True)
    return (
        f'<aside class="sidebar" aria-label="Lists and games">{list_tabs(tab, clips, highlights)}'
        f'<nav class="sidebar-section"><span class="label">Games</span><ul>{items}</ul></nav>{end}</aside>'
    )


def highlights_toolbar(expires: int = 0, pressed: bool = False, count: str = "") -> str:
    """The toolbar of the list Highlights. `expires`: the count of the clips that expire next (the button shows only then)."""
    only = (
        f'<button class="btn expires-btn" type="button" aria-pressed="{"true" if pressed else "false"}" title="Only the clips that expire next">'
        f"Expires next{data(str(expires))}</button>"
        if expires
        else ""
    )
    return (
        '<div class="toolbar" role="toolbar" aria-label="Highlights">'
        '<label class="search"><span class="kbd">/</span><input type="text" placeholder="Search" value="" aria-label="Search highlights"></label>'
        f"{select('Newest', 'Sort')}{only}"
        + (f'<div class="toolbar-end">{data(count, "toolbar-count")}</div>' if count else "")
        + "</div>"
    )


def highlights_selection(count: str, size: str) -> str:
    """The selection toolbar of the list Highlights: Keep is the primary action."""
    return (
        '<div class="toolbar toolbar--selection" role="toolbar" aria-label="Selected clips">'
        f'<span class="selection-count">{data(count)}selected</span>{data(size, "toolbar-count")}'
        + button("Keep", "K", "btn--primary")
        + button("Copy", "Ctrl+C")
        + icon_button("bin", "Delete", "Del")
        + '<div class="toolbar-end">'
        + icon_button("cross", "Clear selection", "Esc", "icon-btn--quiet")
        + "</div></div>"
    )


HIGHLIGHT_GAME_COUNTS = [("Valorant", 139), ("Overwatch 2", 24)]
# The list Clips after 1 Keep: 149 clips, 62 of Valorant.
CLIP_GAME_COUNTS = [(name, count + 1 if name == "Valorant" else count) for name, count in GAMES]


def highlights_library(
    title: str,
    tab: str = "Highlights",
    grid: str = "",
    tool: str = "",
    bar: str = "",
    extra: str = "",
    main: str = "",
    mode: str = "Library",
    top: str = "",
    clips: int = 148,
    highlights: int = 163,
    games: list[tuple[str, int]] | None = None,
    meter: tuple[str, int] = ("3.0", 30),
) -> str:
    """The library with its 2 lists. `tab`: the list that shows. `main`: content in the place of the toolbar and the grid.

    `clips` and `highlights`: the counts of the 2 lists. `games`: the games of the list that shows. `meter`: the cap meter.
    """
    if games is None:
        games = HIGHLIGHT_GAME_COUNTS if tab == "Highlights" else GAMES
    content = main or f'{tool}{bar}<div class="clip-scroll">{grid}</div>{extra}'
    body = (
        (top or highlights_topbar("library"))
        + '<main class="screen"><div class="library-body">'
        + highlights_sidebar(tab, clips, highlights, games, meter)
        + f'<section class="library-main" aria-label="{tab}" data-list="{tab.lower()}">{content}</section></div>'
        + statusbar(mode, HIGHLIGHT_FOLDER if tab == "Highlights" else FOLDER_LINK, queue=QUEUE_IDLE)
        + "</main>"
    )
    return page(title, body)


def library_highlights() -> str:
    """The list Highlights after a session: the label of each clip, Keep, and the cap meter at 30%."""
    grid = grid_with({"Valorant 21:41": "is-hover"}, days=HIGHLIGHT_DAYS)
    return highlights_library("Library, Highlights", grid=grid, tool=highlights_toolbar())


def library_highlights_full() -> str:
    """The list is full. Expires next is pressed: the 3 oldest clips, which the next 5 clips push out."""
    states = {key: "is-expiring" for key in ("Valorant 20:05", "Valorant 19:58", "Valorant 22:47")}
    return highlights_library(
        "Library, Highlights, list full",
        grid=grid_with(states, days=HIGHLIGHT_OLDEST),
        tool=highlights_toolbar(3, True, "3/536"),
        highlights=536,
        games=[("Valorant", 462), ("Overwatch 2", 74)],
        meter=("10.0", 99),
    )


def library_highlights_select() -> str:
    """3 clips are selected: Keep (K) keeps all of them."""
    states = {"Valorant 21:41": "is-selected", "Valorant 21:30": "is-selected is-focus", "Valorant 21:22": "is-selected"}
    grid = grid_with(states, selecting=True, days=HIGHLIGHT_DAYS)
    return highlights_library("Library, Highlights, 3 clips selected", grid=grid, tool=highlights_selection("3", "56.5 MB"), mode="Select")


def library_highlights_kept() -> str:
    """After K on the newest clip: the card is in the list Clips, and the snackbar has Undo."""
    days = [("Today", HIGHLIGHT_DAYS[0][1][1:]), *HIGHLIGHT_DAYS[1:]]
    return highlights_library(
        "Library, Highlights, after Keep",
        grid=grid_with({}, days=days),
        tool=highlights_toolbar(),
        extra=snackbar("check", "Kept", actions=button("Undo", "Ctrl+Z")),
        clips=149,
        highlights=162,
        games=[("Valorant", 138), ("Overwatch 2", 24)],
    )


def library_highlights_empty() -> str:
    """Save highlights is on, fn8 watches Valorant, and the list has no clip yet."""
    main = (
        f'<div class="empty"><span class="highlight-hero">{ico("highlight")}</span>'
        f'<p class="empty-line">No highlights yet{help_tip("No highlights yet", TIP_NO_HIGHLIGHTS)}</p></div>'
    )
    return highlights_library(
        "Library, Highlights, empty",
        main=main,
        top=highlights_topbar("library", "Valorant", "watching"),
        highlights=0,
        games=[],
        meter=("0.0", 0),
    )


def library_highlights_clips() -> str:
    """The list Clips. A kept clip is a clip as each other, and it keeps its label. 3 older clips have a label too."""
    kept = clip(None, "Valorant", "21:41", "0:30", "18.6", highlight="3 kills")
    days = [("Today", [kept, *DAYS[0][1]]), *DAYS[1:]]
    labels = {"Clutch 1v3 on Ascent": {"highlight": "Clutch"}, "Widow 4k": {"highlight": "4 kills"}, "Flick": {"highlight": "Kill"}}
    return highlights_library(
        "Library, Clips with kept highlights",
        tab="Clips",
        grid=grid_with({}, labels, days=days),
        tool=toolbar(),
        clips=149,
        highlights=162,
        games=CLIP_GAME_COUNTS,
    )


def library_highlights_lost() -> str:
    """fn8 records Valorant and cannot find its kill banner: the info bar shows in both lists of the library."""
    return highlights_library(
        "Library, Highlights, detection lost",
        grid=grid_with({}, days=HIGHLIGHT_DAYS),
        tool=highlights_toolbar(),
        bar=lost_bar(),
        top=highlights_topbar("library", "Valorant", "lost"),
    )


# ---- The editor: the highlights lane.

# kind: (name for a screen reader, symbol, word next to the symbol)
HIGHLIGHT_MARKS = {
    "kill": ("Kill", "highlight", ""),
    "death": ("Death", "highlight-off", ""),
    "ace": ("Ace", "highlight", "Ace"),
    "clutch": ("Clutch", "highlight", "Clutch"),
}

# The clip `3 kills`: 3 kills with 4 s or less between them. The clip ends 4 s after the last kill.
THREE_KILLS = ((19.0, "kill"), (22.4, "kill"), (26.0, "kill"))


def highlight_mark(time: float, kind: str, seconds: float) -> str:
    """One mark of the highlights lane. The word of an ace or a clutch is at the left when it does not fit at the right."""
    name, icon, word = HIGHLIGHT_MARKS[kind]
    end = bool(word) and (seconds - time) / seconds < 0.12
    place = f"right: {(1 - time / seconds) * 100:.3f}%" if end else f"left: {time / seconds * 100:.3f}%"
    return (
        f'<button class="highlight-mark{" highlight-mark--end" if end else ""}" type="button" data-kind="{kind}" style="{place}" '
        f'aria-label="{name} at {clock(time)}" title="{name} · {clock(time)}">{ico(icon)}{f"<span>{word}</span>" if word else ""}</button>'
    )


def highlight_lane(highlights: tuple[tuple[float, str], ...], seconds: float) -> str:
    """The highlights lane of the timeline: one mark for each highlight in the clip, and the count in the head."""
    marks = "".join(highlight_mark(time, kind, seconds) for time, kind in highlights)
    return (
        '<div class="tl-row tl-row--highlights" role="group" aria-label="Highlights">'
        f'<div class="tl-head"><span class="label">Highlights</span>{data(str(len(highlights)), "tl-head-data")}</div>'
        f'<div class="tl-body">{marks}</div></div>'
    )


def keep_button(kept: bool = False) -> str:
    """Keep in the editor header of a clip of the list Highlights. After the click: Kept, with no action."""
    if kept:
        return f'<button class="btn keep-btn" type="button" data-state="kept" aria-disabled="true"><span class="btn-state">{ico("check")}Kept</span></button>'
    return button("Keep", "K", "keep-btn", 'data-state="keep" title="Keep this clip (K)"')


def editor_highlights() -> str:
    """A clip of the list Highlights in the editor: the highlights lane with 3 kills, the label, and Keep in the header."""
    panel = (
        panel_tabs("Export")
        + version_targets(("18.6", "18.6", "18.6"), "20 MB")
        + size_meter("18.6", "20 MB", 93, "1600 x 900 · 60 fps · 30.0 s")
        + infobar("info", "Already fits", tip=TIP_FITS, role="status", tip_cls="help--end")
        + version_actions("none", quick=False)
    )
    return editor(
        "Editor, highlights",
        clip_title="Valorant",
        meta="Fri 4 Dec, 21:41 · 0:30 · 1600 x 900 · 60 fps",
        clip_badge='<span class="highlight-tag">3 kills</span>' + badge("18.6", "20 MB") + keep_button(),
        scene="valorant footage--hud",
        time="<b>0:14.2</b> / 0:30.0",
        length="30.0 s",
        length_title="Selection: 0:00.0 to 0:30.0",
        file="Highlights\\Valorant 2026-12-04 21-41-33.mp4",
        line=timeline(30, "valorant", 0, 30, 14.2, highlights=THREE_KILLS),
        panel=panel,
        panel_label="Export",
        queue=QUEUE_IDLE,
        copy=copy_button("original"),
        top=highlights_topbar("library"),
    )


# ---- The tray and the 2 sheets.

# (Save highlights, the recorder, the line of the menu, the tooltip of the icon)
TRAY_HIGHLIGHTS = [
    ("Off", "Each state", "", "No change"),
    ("On", "fn8 waits for a game, or the desktop records", "Highlights: on", "No change"),
    ("On", "Valorant records, and the detection works", "Highlights: watching Valorant", "fn8: buffering Valorant, 30 s, 20 MB, highlights on"),
    ("On", "Valorant records, and fn8 cannot find its kill banner", "Highlights: no detection in Valorant", "fn8: buffering Valorant, 30 s, 20 MB, no highlight detection"),
    ("On", "Elden Ring records: a game with no detector", "Highlights: not in Elden Ring", "No change"),
    ("On", "Valorant records, and its switch in Settings > Highlights is off", "Highlights: off for Valorant", "No change"),
]


def tray_menu(status_line: str, highlights_line: str) -> str:
    """The tray menu of design/spec.md section 4.3 with the line of the highlights below the status line."""

    def info(text: str) -> str:
        return f'<div class="menu-item" role="menuitem" tabindex="-1" aria-disabled="true">{data(text)}</div>'

    def item(label: str, key: str = "", checked: bool = False) -> str:
        end = ico("check") if checked else hint(key) if key else ""
        state = ' aria-checked="true"' if checked else ""
        return f'<div class="menu-item" role="menuitem" tabindex="-1"{state}><span>{label}</span>{end}</div>'

    separator = '<div class="menu-separator" role="separator"></div>'
    return (
        f'<div class="menu" role="menu" aria-label="Tray menu">{info(status_line)}{info(highlights_line) if highlights_line else ""}{separator}'
        f'{item("Save clip", "F8")}{item("Buffer on", checked=True)}{separator}{item("Open library")}{item("Settings")}{separator}{item("Quit fn8")}</div>'
    )


def tray_highlights() -> str:
    """The tray with Save highlights on: one line in the menu, a longer tooltip, and no sign at an automatic save."""
    head = "".join(doc("th", text) for text in ("Save highlights", "The recorder", "Line 2 of the menu", "Tooltip of the icon"))
    rows = "".join(
        f'<tr><td data-doc><b>{on}</b></td><td data-doc>{recorder}</td><td data-doc>{line or "No line"}</td><td class="dim" data-doc data-tray-tip>{tooltip}</td></tr>'
        for on, recorder, line, tooltip in TRAY_HIGHLIGHTS
    )
    saves = "".join(
        f"<tr><td data-doc><b>{name}</b></td><td data-doc>{icon}</td><td data-doc>{sound}</td><td data-doc>{other}</td></tr>"
        for name, icon, sound, other in (
            ("F8", "The icon of Saving for 1 s", "The save sound, if Settings > Save > Sound is on", "No change"),
            ("A highlight", "No change: the icon of Buffering stays", "No sound. With Settings > Highlights > Sound on: the save sound.", "No notification, no pop-up, no window"),
        )
    )
    save_head = "".join(doc("th", text) for text in ("Save", "Tray icon", "Sound", "Other signs"))
    body = (
        doc("h1", "fn8 v2 tray: highlights")
        + doc(
            "p",
            "The tray shows the state of the highlights in one line of its menu, below the status line. fn8 shows no notification. "
            "With Save highlights off, the tray is as before: no line, no word.",
            "sheet-lead",
        )
        + doc("h2", "The line of the menu and the tooltip")
        + f'<table class="sheet-table"><thead><tr>{head}</tr></thead><tbody>{rows}</tbody></table>'
        + doc("h2", "The menu")
        + row(
            specimen("Save highlights off: as before", tray_menu("Buffering: Valorant, 30 s, 20 MB", "")),
            specimen("fn8 watches Valorant", tray_menu("Buffering: Valorant, 30 s, 20 MB", "Highlights: watching Valorant")),
            specimen("The detection stopped", tray_menu("Buffering: Valorant, 30 s, 20 MB", "Highlights: no detection in Valorant")),
            specimen("A game with no detector", tray_menu("Buffering: Elden Ring, 30 s, 20 MB", "Highlights: not in Elden Ring")),
        )
        + doc("h2", "A save: F8 and a highlight")
        + f'<table class="sheet-table"><thead><tr>{save_head}</tr></thead><tbody>{saves}</tbody></table>'
    )
    return page("Tray: highlights", body, sheet=True)


# ---- The rule that puts highlights into one clip (section 20.3). The pictures of the sheet come from this function.

WAIT = 4  # seconds after a highlight in which the next highlight starts the wait again
LEAD = 5  # a new clip replaces an older clip only if it shows the first highlight of that clip this many seconds after its start
ALL_ON = frozenset(HIGHLIGHT_ROWS)
DEFAULT_ON = frozenset(name for name, (_, default) in HIGHLIGHT_ROWS.items() if default)
KIND_SWITCH = {"ace": "Ace", "clutch": "Clutch", "death": "Death"}


def highlight_clips(highlights: tuple[tuple[float, str], ...], on: frozenset[str] = ALL_ON, seconds: int = 30) -> list[tuple[float, str, bool]]:
    """The clips that fn8 saves by itself for the highlights of a match: (end, label, replaced) for each clip, oldest first.

    `highlights`: (time, kind) in the order of the time. An ace is the kill that makes it. `on`: the switches of
    Settings > Highlights that are on. `replaced`: a newer clip shows each highlight of this clip, so fn8 deleted it.
    """

    def counts(kind: str) -> bool:
        kill = kind in ("kill", "ace") and bool(on & {"Kill", "Multi-kill"})
        return kill or KIND_SWITCH.get(kind) in on

    counted = [item for item in highlights if counts(item[1])]
    clips: list[list] = []  # [end, label, replaced, the highlights that the clip shows]
    for index, (time, _) in enumerate(counted):
        if index + 1 < len(counted) and counted[index + 1][0] - time <= WAIT:
            continue  # the next highlight is in the wait, so the wait starts again
        end = time + WAIT
        shown = [item for item in counted if end - seconds <= item[0] <= end]
        kinds = {kind for _, kind in shown}
        kills = sum(kind in ("kill", "ace") for _, kind in shown)
        merge = "Multi-kill" in on  # Multi-kill off: each kill makes a clip KILL, and no clip replaces a clip
        # The labels from the strongest to the weakest: (label, its switch, the clip shows it).
        labels = (
            ("Ace", "Ace", "ace" in kinds),
            ("Clutch", "Clutch", "clutch" in kinds),
            (f"{kills} kills", "Multi-kill", kills >= 2),
            ("Kill", "Kill", kills >= 1),  # also the label of 2 kills or more while Multi-kill is off
            ("Death", "Death", "death" in kinds),
        )
        label = next((label for label, switch_name, shows in labels if shows and switch_name in on), "")
        if not label:
            continue  # no label of this clip has its switch on: fn8 saves no clip
        for older in clips:
            # No clip replaces a clip DEATH: its use is the time before the death.
            if merge and older[1] != "Death" and not older[2] and all(item in shown for item in older[3]) and older[3][0][0] >= end - seconds + LEAD:
                older[2] = True
        clips.append([end, label, False, shown])
    return [(end, label, replaced) for end, label, replaced, _ in clips]


# The pictures of the rule: (text, seconds on the axis, highlights, switches that are on, labels of the clips that stay).
RULE_CASES = [
    ("A. 3 kills in 6.5 s: 1 clip with the label 3 KILLS. It ends 4 s after the last kill.", 60, ((20, "kill"), (23, "kill"), (26.5, "kill")), ALL_ON, ["3 kills"]),
    (
        "B. 2 kills with 9 s between them: 1 clip with the label 2 KILLS. It shows both kills, so it replaces the first clip. Kill 1 is at 0:17 of the clip.",
        60,
        ((28, "kill"), (37, "kill")),
        ALL_ON,
        ["2 kills"],
    ),
    ("C. A kill, and your death 2 s later: 1 clip. The label is the strongest highlight (KILL), and the clip has 2 marks.", 60, ((26, "kill"), (28, "death")), ALL_ON, ["Kill"]),
    (
        "D. A slow ace, 5 kills in 36 s: 2 clips. 3 KILLS shows kills 1 to 3, and ACE shows kills 3 to 5. The 2 clips share 8 s.",
        75,
        ((26, "kill"), (33, "kill"), (40, "kill"), (59, "kill"), (62, "ace")),
        ALL_ON,
        ["3 kills", "Ace"],
    ),
    ("E. 2 kills with 28 s between them: 2 clips with the label KILL. The second clip starts after kill 1.", 75, ((30, "kill"), (58, "kill")), ALL_ON, ["Kill", "Kill"]),
    (
        "F. Kill is off and Multi-kill is on (the default), 2 kills with 9 s between them: no clip after kill 1, and 1 clip 2 KILLS after kill 2.",
        60,
        ((28, "kill"), (37, "kill")),
        DEFAULT_ON,
        ["2 kills"],
    ),
]

# Edge cases of the rule. The integrator decided each of them on 2026-12-07 (section 20.3 of the spec).
EDGE_CASES = [
    (
        "G. 2 kills with 25 s between them: 2 clips. The clip 2 KILLS shows kill 1 at 0:01, so the clip KILL stays. The label counts each kill of the clip.",
        60,
        ((30, "kill"), (55, "kill")),
        ALL_ON,
        ["Kill", "2 kills"],
    ),
    (
        "H. Kill is on and Multi-kill is off, 2 kills with 9 s between them: 2 clips KILL. Each kill makes a clip, and no clip replaces a clip.",
        60,
        ((28, "kill"), (37, "kill")),
        ALL_ON - {"Multi-kill"},
        ["Kill", "Kill"],
    ),
    (
        "I. Your death, and a kill 18 s later: 2 clips. No clip replaces a clip DEATH, so it keeps its 26 s before your death.",
        60,
        ((30, "death"), (48, "kill")),
        ALL_ON,
        ["Death", "Kill"],
    ),
]


def group_diagram(span: int, highlights: tuple[tuple[float, str], ...], on: frozenset[str], stays: list[str]) -> str:
    """`span` seconds of a match: the highlights on the time axis, and one bar for each clip that fn8 saves.

    The clips come from highlight_clips(). A clip has the clip length of the settings (30 s). A clip that a newer clip
    replaced has a dashed frame and the word `replaced`. `stays`: the labels of the clips that stay, as the text of the
    picture says them. The build stops if the rule gives other clips.
    """
    clips = highlight_clips(highlights, on)
    found = [label for _, label, replaced in clips if not replaced]
    assert found == stays, f"the rule of section 20.3 gives the clips {found}, and the sheet says {stays}"

    def percent(value: float) -> str:
        return f"{value / span * 100:.3f}%"

    def bar(index: int, end: float, label: str, replaced: bool) -> str:
        frame = "border: var(--line) dashed var(--stroke-control)" if replaced else "border: var(--line) solid var(--stroke-control); background: var(--surface-raised)"
        tag_style = ' style="border-style: dashed; color: var(--text-secondary)"' if replaced else ""
        return (
            f'<div style="position: absolute; top: {48 + 24 * index}px; left: {percent(end - 30)}; width: {percent(30)}; height: 20px; display: flex; '
            f'align-items: center; justify-content: space-between; padding: 0 4px; {frame}">'
            f'{doc("span", "replaced" if replaced else "30 s", "dim")}<span class="highlight-tag"{tag_style}>{label}</span></div>'
        )

    ticks = "".join(f'<span style="left: {percent(tick)}" data-doc>{tick // 60}:{tick % 60:02d}</span>' for tick in range(0, span, 10))
    marks = "".join(highlight_mark(time, kind, span) for time, kind in highlights)
    bars = "".join(bar(index, *item) for index, item in enumerate(clips))
    return (
        f'<div style="position: relative; width: 696px; height: {48 + 24 * len(clips)}px"><div class="ruler" style="--seconds: {span}">{ticks}</div>'
        f'<div style="position: absolute; top: 24px; right: 0; left: 0; height: 20px">{marks}</div>{bars}</div>'
    )


def components_highlights() -> str:
    """Each state of section 20 on one sheet, and the rule that puts highlights into one clip."""

    def bar(label: str, game: str = "", highlights: str = "") -> str:
        return row(specimen(label, f'<div style="width: 800px">{highlights_topbar("library", game, highlights)}</div>'))

    def card_specimen(label: str, item: dict, state: str = "") -> str:
        return specimen(label, card(item, "Today", state), "specimen--card")

    def wide(label: str, content: str, width: int = 640, room: int = 0) -> str:
        return specimen(label, f'<div style="width: {width}px; padding-bottom: {room}px">{content}</div>')

    def lane_specimen_of(label: str, highlights: tuple[tuple[float, str], ...], subs: tuple = ()) -> str:
        return specimen(label, timeline(30, "valorant", 0, 30, 14.2, tracks=[("game", 0, False)], highlights=highlights, subs=subs))

    sample = highlight_clip("3 kills", "Valorant", "21:41", "18.6")
    kept = clip("Clutch 1v3 on Ascent", "Valorant", "21:30", "0:30", "18.4", favorite=True, highlight="Clutch")
    body = (
        doc("h1", "fn8 v2 components: highlights")
        + doc(
            "p",
            "A highlight is a kill, a multi-kill, an ace, a clutch or the death of the player. fn8 finds it in its own recording and saves a clip "
            'into the list Highlights, with no key press. Save highlights is off by default. Add "#light" to the address for the light theme.',
            "sheet-lead",
        )
        + doc("h2", "Which highlights go into one clip (the rule of the owner, answer 2)")
        + doc(
            "p",
            "Rule: after a highlight, fn8 waits 4 s. A highlight in these 4 s starts the wait again. Then fn8 saves the last 30 s "
            "(the clip length of the settings). The label counts your kills in these 30 s. A new clip that shows each highlight of an "
            "older clip, 5 s or more after its start, replaces that clip. Each bar below is one clip. A dashed bar is a clip that fn8 "
            "replaced: it is gone. A solid diamond is a kill, a frame is a death. Each of the 5 switches is on, if the text does not name a switch.",
            "sheet-lead",
        )
        + "".join(row(specimen(text, group_diagram(span, highlights, on, stays))) for text, span, highlights, on, stays in RULE_CASES)
        + doc("h2", "Edge cases of the rule (decided by the integrator)")
        + "".join(row(specimen(text, group_diagram(span, highlights, on, stays))) for text, span, highlights, on, stays in EDGE_CASES)
        + doc("h2", "Clip card: the label is a cell at the left of the length")
        + row(
            card_specimen("List Highlights: Keep is the main button, and the card has no star", sample),
            card_specimen("Hover: Select and More", sample, "is-hover"),
            card_specimen("Selected", sample, "is-selected"),
            card_specimen("Expires next: a dashed frame and a dashed cell", sample, "is-expiring"),
        )
        + row(
            card_specimen("List Clips: a kept clip. It has the star and Copy again.", {**sample, "auto": False}),
            card_specimen("List Clips: a clip with a title and a label", kept),
            card_specimen("Label ACE", highlight_clip("Ace", "Valorant", "21:30", "19.1")),
            card_specimen("Label DEATH", highlight_clip("Death", "Valorant", "21:39", "17.9")),
        )
        + doc("h2", "Library: the 2 lists, the cap meter, the toolbar")
        + row(
            wide("The list Clips shows", list_tabs("Clips", 148, 163), 208),
            wide("The list Highlights shows (key H)", list_tabs("Highlights", 148, 163), 208),
            wide("Counts of 4 digits: each tab shows its whole text", list_tabs("Highlights", 1204, 1038), 208),
        )
        + row(
            wide("Cap meter, 30%", cap_meter("3.0", 30), 208, 48),
            wide("Cap meter, the list is full", cap_meter("10.0", 99), 208, 48),
            wide("Cap meter, no clip", cap_meter("0.0", 0), 208, 48),
        )
        + row(
            wide("Toolbar: no clip expires next", highlights_toolbar()),
            wide("Toolbar: 3 clips expire next", highlights_toolbar(3)),
        )
        + row(
            wide("Toolbar: only the clips that expire next", highlights_toolbar(3, True, "3/536")),
            wide("Selection toolbar: Keep is the primary action", highlights_selection("3", "56.5 MB")),
        )
        + row(
            specimen("After Keep of 1 clip", snackbar("check", "Kept", actions=button("Undo", "Ctrl+Z"))),
            specimen("After Keep of a selection", snackbar("check", "Kept", actions=data("3 clips") + button("Undo", "Ctrl+Z"))),
            specimen("Card menu in the list Highlights", menu(HIGHLIGHT_CARD_MENU, aria="Clip of the list Highlights")),
            specimen("Keys: the list Highlights", keys_list(HIGHLIGHT_LIBRARY_KEYS)),
            specimen("Keys: 3 new rows of the editor", keys_list(HIGHLIGHT_EDITOR_KEYS)),
        )
        + doc("h2", "Top bar: the state of the highlights at the end of the recorder status")
        + bar("Save highlights off, or a game with no detector: no sign", "Elden Ring")
        + bar("fn8 watches Valorant for highlights: the tag HIGHLIGHTS", "Valorant", "watching")
        + bar("The detection stopped: a warning mark and the tag NO DETECTION", "Valorant", "lost")
        + bar("A long name of a game: the name gets \"…\", and the tag stays whole", "Tom Clancy's Rainbow Six Siege X", "lost")
        + bar("No game: the top bar of section 17, with no sign")
        + doc("h2", "Settings > Highlights: the states of a game")
        + row(
            wide(
                "Ready, Watching, No detection, Not supported, and a game that the user turned off",
                highlight_game_list([("Valorant", "ready"), ("Valorant", "watching"), ("Valorant", "lost"), ("Elden Ring", "unsupported"), ("Overwatch 2", "off")]),
            )
        )
        + row(
            wide("Info bar: the detection stopped (library and settings), the picture is not 16:9", lost_bar(), room=48),
            wide("Info bar: the detection stopped, the picture has black bars", lost_bar(tip=TIP_HIGHLIGHT_BLACK_BARS), room=48),
            wide(
                "Info bar: the new cap is below the size of the list (settings, below the row Cap)",
                infobar("warning", "Clips expire", "12 clips · 228 MB", TIP_CAP_LOWER, button("Undo"), role="status"),
                room=48,
            ),
        )
        + doc("h2", "Editor: the highlights lane, and Keep in the header")
        + row(lane_specimen_of("3 kills. The line of a mark stops at the bottom edge of the video.", THREE_KILLS))
        + row(lane_specimen_of("A kill and a death: the death is a frame", ((24.4, "kill"), (26.0, "death"))))
        + row(lane_specimen_of("An ace: the last kill has the word ACE. 2 older kills are in the clip too.", ((12.5, "kill"), (22.8, "kill"), (26.0, "ace"))))
        + row(lane_specimen_of("A clutch: the mark is at the end of the round", ((18.3, "kill"), (23.1, "kill"), (26.0, "clutch"))))
        + row(lane_specimen_of("With subtitles: the highlights lane is the first lane below the ruler", THREE_KILLS, sub_states(FLICK_LINES)))
        + row(
            specimen("Header: the label of the clip", '<span class="highlight-tag">3 kills</span>'),
            specimen("Header: Keep (a clip of the list Highlights)", keep_button()),
            specimen("Header: after Keep", keep_button(True)),
        )
        + doc("h2", "The 2 symbols")
        + row(specimen("A highlight (kill, ace, clutch)", ico("highlight")), specimen("A death", ico("highlight-off")))
    )
    return page("Components: highlights", body, sheet=True)


PAGES.update(
    {
        "settings-highlights": ("Settings: Highlights", "Save highlights is on, and fn8 watches Valorant", settings_highlights),
        "settings-highlights-off": ("Settings: Highlights, off", "The default: 2 rows, and no detector work", settings_highlights_off),
        "settings-highlights-first": ("Settings: Highlights, first use", "The tooltip of Reads opens by itself, and no game runs", settings_highlights_first),
        "settings-highlights-unsupported": ("Settings: Highlights, game with no detector", "Elden Ring records: Not supported", settings_highlights_unsupported),
        "settings-highlights-lost": ("Settings: Highlights, detection lost", "No detection in Valorant: the row, the info bar, the top bar", settings_highlights_lost),
        "library-highlights": ("Library: Highlights", "The clips that fn8 saved by itself: labels, Keep, the cap meter", library_highlights),
        "library-highlights-full": ("Library: Highlights, list full", "The 3 clips that expire next", library_highlights_full),
        "library-highlights-select": ("Library: Highlights, multi-select", "Keep for 3 clips", library_highlights_select),
        "library-highlights-kept": ("Library: Highlights, after Keep", "The snackbar Kept with Undo", library_highlights_kept),
        "library-highlights-empty": ("Library: Highlights, empty", "fn8 watches Valorant, and no highlight happened yet", library_highlights_empty),
        "library-highlights-clips": ("Library: Clips with kept highlights", "A kept clip keeps its label", library_highlights_clips),
        "library-highlights-lost": ("Library: Highlights, detection lost", "The info bar No detection", library_highlights_lost),
        "editor-highlights": ("Editor: highlights", "The highlights lane with 3 kills, the label and Keep", editor_highlights),
        "tray-highlights": ("Tray: highlights", "The line of the menu and the tooltip in each state", tray_highlights),
        "components-highlights": ("Components: highlights", "The rule of the clips in 9 pictures, each label, each state", components_highlights),
    }
)


# ---------------------------------------------------------------- PC check, buffer health and tray menu (section 21, WP-D16)

# fn8 looks at the PC for programs and settings that can stop or slow the clips. Settings > PC check and step 1
# of the first run show each finding. The top bar shows a buffer that is on and gets no video. The tray menu is
# new. Each program, each number and each time below is invented: build.py reads no process list, no registry
# and no disk. The styles of this section are at the end of components.css.
# This block adds its pages at its end, so that the older parts of this file do not change.

# The settings with the section PC check, between Subtitles and App.
PC_SECTIONS = {**{name: href for name, href in HIGHLIGHT_SECTIONS.items() if name != "App"}, "PC check": "settings-pc-check.html", "App": SECTIONS["App"]}

PC_NAME_LIMIT = 22  # the characters of the name of a finding that a row shows
PC_DETAIL_LIMIT = 30  # the characters of its detail
PC_RUN_TIME = "21:30:04"

TIP_PC_RUN = "fn8 checks this PC when it starts and when a game starts, and it uses no network."
TIP_PC_FOUND = "fn8 looks for other recorders, key conflicts, overlays, sound mixers, PC limits and anti-cheat software."
TIP_PC_FIRST_RUN = "These programs or settings can stop or slow clips, and Settings > PC check shows them again."
TIP_PC_FAILED = "fn8 cannot read the list of the programs that run."
TIP_NO_VIDEO = "Valorant gave no picture for 5 s and a restart did not help, so run the PC check."
TITLE_PC_RUN = "Check this PC again now"

# level: (symbol, class of the mark, word, title of its count). The order is the order of the list: the most severe level first.
PC_LEVELS = {
    "blocks": ("state-error", " mark--inv", "Blocks", "Clips fail until you fix this"),
    "may-affect": ("bang", " mark--mid", "May affect", "This can cost FPS, sound or a clip"),
    "info": ("info", "", "Info", "No action is necessary"),
}

# action: (word of the button, name for a screen reader, title). A finding has 1 button or none.
PC_ACTIONS = {
    "key": ("Change key", "Change save key", "Open Settings > Save and change the key"),
    "windows": ("Open", "Open Windows settings", "Open Windows Settings > Gaming > Captures"),
}

# One finding: (level, name, detail, fix, action). The fix is the tooltip of the row.
PC_FINDINGS = [
    ("blocks", "Valorant", "Runs as administrator", "fn8 cannot see F8 in a game that runs as administrator, so start the game without administrator rights.", ""),
    ("may-affect", "NVIDIA Instant Replay", "On · 1 encoder session", "Instant Replay records the same game, so turn it off in the NVIDIA app.", ""),
    ("may-affect", "RivaTuner", "Overlay on", "RivaTuner draws in the game, so close it if a clip shows no picture.", ""),
    ("may-affect", "F8", "Taken by another program", "A different program also acts on F8, so change the save key or free F8 there.", "key"),
    ("may-affect", "Xbox Game Bar", "Background recording on", "Windows records in the background too, so turn it off in Settings > Gaming > Captures.", "windows"),
    ("may-affect", "GPU driver", "14 months old · 551.23", "An old driver can make the encoder fail, so install the current NVIDIA driver.", ""),
    ("info", "Vanguard", "Anti-cheat · runs", "fn8 reads no game memory and puts nothing in the game, so no action is necessary.", ""),
]

PC_DISK = ("blocks", "Disk", "0.4 GB free · C:", "The disk of the clip folder is almost full, so make room or change the folder in Settings > Storage.", "")
# The findings of the first run: no game runs yet.
PC_FINDINGS_FIRST_RUN = [PC_DISK, PC_FINDINGS[1], PC_FINDINGS[4], PC_FINDINGS[6]]
PC_LONG = (
    "may-affect",
    "The Elder Scrolls V: Skyrim Special Edition",
    "Exclusive fullscreen on monitor 2, 2560 x 1440",
    "Exclusive fullscreen can stop the capture, so set the game to borderless mode.",
    "",
)


def pc_mark(level: str, spoken: bool = True) -> str:
    """The mark of a level. `spoken`: false where the word of the level is next to the mark."""
    icon, cls, word, _ = PC_LEVELS[level]
    name = f'role="img" aria-label="{word}"' if spoken else 'aria-hidden="true"'
    return f'<span class="mark{cls}" {name}>{ico(icon)}</span>'


def pc_text(text: str, limit: int, cls: str) -> str:
    """The name or the detail of a finding. A longer text shows its first characters and "…": the title has the whole text."""
    if len(text) <= limit:
        return f'<span class="{cls}" title="{text}" data-content>{text}</span>'
    short = text[: limit - 1] + "…"
    return f'<span class="{cls}" title="{text}" data-content><span aria-hidden="true">{short}</span><span class="visually-hidden">{text}</span></span>'


def pc_finding(level: str, name: str, detail: str, fix: str, action: str = "", tip_open: bool = False, buttons: bool = True) -> str:
    """One finding: the mark of its level, the name, the detail, the fix as a tooltip, and 1 button or none."""
    act = ""
    if action and buttons:
        word, spoken, title = PC_ACTIONS[action]
        act = button(word, attrs=f'aria-label="{spoken}" title="{title}"')
    return (
        f'<li class="pc-finding" data-level="{level}">{pc_mark(level)}{pc_text(name, PC_NAME_LIMIT, "pc-name")}'
        f'{pc_text(detail, PC_DETAIL_LIMIT, "pc-detail")}{help_tip(name, fix, "help--end", tip_open)}{act}</li>'
    )


def pc_sorted(findings: list[tuple]) -> list[tuple]:
    """The most severe level first. Inside a level, the order of the engine stays."""
    order = list(PC_LEVELS)
    return sorted(findings, key=lambda finding: order.index(finding[0]))


def pc_list(findings: list[tuple], open_fix: int = -1, buttons: bool = True) -> str:
    rows = "".join(pc_finding(*finding, tip_open=index == open_fix, buttons=buttons) for index, finding in enumerate(pc_sorted(findings)))
    return f'<ul class="pc-list" aria-label="Findings">{rows}</ul>'


def pc_levels(findings: list[tuple]) -> str:
    """The counts of the row Found: for each level its mark, its count and its word."""
    cells = ""
    for level, (_, _, word, title) in PC_LEVELS.items():
        count = sum(1 for finding in findings if finding[0] == level)
        cells += f'<span class="pc-level" data-level="{level}" data-count="{count}" title="{word}: {title}">{pc_mark(level, spoken=False)}{data(str(count))}<span>{word}</span></span>'
    return f'<div class="pc-levels" role="group" aria-label="Findings by level">{cells}</div>'


def pc_found(findings: list[tuple], state: str = "done", tip_open: bool = False, open_fix: int = -1) -> str:
    """The row Found and the list below it. `state`: "done", or "first" while the first run of the check is in progress."""
    counts = pc_levels(findings) if state == "done" else ""
    head = f'<div class="game-head"><div class="setting-name"><span>Found</span>{help_tip("Found", TIP_PC_FOUND, is_open=tip_open)}</div>{counts}</div>'
    if state == "first":
        body = f'<div class="pc-empty" role="status">{mark("wait")}<span>Checking</span></div>'
    elif not findings:
        body = f'<div class="pc-empty" role="status">{mark("ok")}<span>Nothing found</span></div>'
    else:
        body = pc_list(findings, open_fix)
    return f'<div class="pc-found" data-pc-found="{state}">{head}{body}</div>'


def pc_run_row(state: str = "idle", time: str = PC_RUN_TIME, tip_open: bool = False) -> str:
    """The row Last run. `state`: "idle", "running" (a later run: the last result stays) or "first" (no result yet)."""
    busy = ' aria-busy="true" aria-disabled="true"' if state != "idle" else ""
    when = data(time, "dim") if state != "first" else ""
    control = when + button("Run" if state == "idle" else "Running", cls="pc-run", attrs=f'aria-label="Run PC check" title="{TITLE_PC_RUN}"{busy}')
    return sub_setting("Last run", TIP_PC_RUN, control, f'data-pc-run="{state}"', tip_open=tip_open)


def pc_failed_bar() -> str:
    """The check did not run. The tooltip is the error text of the command: this one is invented."""
    return infobar("error", "PC check failed", tip=TIP_PC_FAILED, actions=button("Retry"))


def pc_rows(findings: list[tuple] | None = None, run: str = "idle", open_fix: int = -1, failed: bool = False) -> str:
    findings = PC_FINDINGS if findings is None else findings
    return pc_run_row(run) + (pc_failed_bar() if failed else "") + pc_found(findings, "first" if run == "first" else "done", open_fix=open_fix)


def pc_view(title: str, **rows) -> str:
    """Settings > PC check while a game records: the case of the owner (the buffer is on, and a clip fails)."""
    return settings("PC check", pc_rows(**rows), title=title, top=buffer_topbar("settings", "game"), sections=PC_SECTIONS, queue=QUEUE_IDLE)


def settings_pc_check() -> str:
    """7 findings in 3 levels. The tooltip of the first finding is open: it has the fix."""
    return pc_view("Settings, PC check", open_fix=0)


def settings_pc_check_clear() -> str:
    """The empty state: fn8 found nothing."""
    return pc_view("Settings, PC check, nothing found", findings=[])


def settings_pc_check_running() -> str:
    """A run is in progress: the button reads Running, and the findings of the last run stay."""
    return pc_view("Settings, PC check, run in progress", run="running")


# ---- The first run: the line PC check of step 1.


def pc_line(findings: list[tuple], state: str = "done") -> str:
    """The line PC check of step 1, and the findings below it. Info findings do not show here.

    `state`: "done", or "running" (the first run of the check: no result yet). The box shows the 5 most severe
    findings: the count is that of each finding of the levels Blocks and May affect.
    """
    shown = [finding for finding in pc_sorted(findings) if finding[0] != "info"]
    if state == "running":
        line = mark("wait")
    elif not shown:
        line = mark("ok")
    else:
        line = pc_mark(shown[0][0])
    line += '<span class="check-name">PC check</span>'
    below = ""
    if state == "done" and shown:
        line += data(f"{len(shown)} found", "check-data") + help_tip("PC check", TIP_PC_FIRST_RUN, "help--end") + button("Run", attrs=f'aria-label="Run PC check" title="{TITLE_PC_RUN}"')
        below = f'<li class="pc-sub">{pc_list(shown[:5], buttons=False)}</li>'
    return f'<li class="check" data-pc-line="{state}">{line}</li>{below}'


def first_run_pc(title: str, findings: list[tuple], state: str = "done") -> str:
    content = '<ul class="checks">' + check_row("ok", "Recorder") + check_row("ok", "Encoder", "h264_nvenc 1600x900 60 fps 4.94 Mbps") + pc_line(findings, state) + "</ul>"
    return first_run(title, 1, content, next_focus=True)


def first_run_1_pc() -> str:
    """Step 1 with 3 findings, 1 of them of the level Blocks. Next stays on."""
    return first_run_pc("First run, step 1, PC check", PC_FINDINGS_FIRST_RUN)


def first_run_1_pc_clear() -> str:
    """Step 1 when the check found nothing: 3 check marks."""
    return first_run_pc("First run, step 1, PC check, nothing found", [])


# ---- The health of the buffer: the top bar while the buffer is on and gets no video.


def health_status(health: str, status_id: str = "", game: str = "Valorant") -> str:
    """The recorder status of section 21.7. `health`: "restarting" (no video for 5 s: fn8 restarts the buffer once)
    or "stalled" (the restart did not help: the state Error)."""
    id_html = f' id="{status_id}"' if status_id else ""
    if health == "restarting":
        full = f"No video from {game} for 5 s. fn8 restarts the buffer."
        return (
            f'<div class="status"{id_html} data-state="buffering" data-source="game" data-health="restarting" role="status" aria-label="{full}" title="{full}">'
            f'{mark("wait")}<span>Restarting</span></div>'
        )
    full = f"Error: No video from {game}"
    return (
        f'<div class="status status--error"{id_html} data-state="error" data-health="stalled" role="status" aria-label="{full}" title="{full}">'
        f'{ico("state-error")}{data("No video")}</div>'
    )


def health_topbar(active: str, health: str) -> str:
    """The top bar of section 17 with the health of the buffer. The cell On stays selected: it is the mode that the user selected."""
    number = next(_status_numbers)
    status_id = "buffer-status" if number == 1 else f"buffer-status-{number}"
    return topbar(active, status_html=health_status(health, status_id), switch_html=buffer_cells("On", status_id))


def no_video_bar() -> str:
    """The info bar of the library after a restart that did not help."""
    return infobar("error", "No video", "Valorant · 21:44", TIP_NO_VIDEO, button("Retry", cls="btn--primary") + button("PC check"))


def buffer_restarting() -> str:
    """The buffer is on, and no video arrived for 5 s: fn8 restarts the buffer once."""
    return library("Buffer: no video, fn8 restarts", top=health_topbar("library", "restarting"))


def buffer_no_video() -> str:
    """The restart did not help: the state Error with the reason, and the info bar with Retry and PC check."""
    return library("Buffer: no video, error", top=health_topbar("library", "stalled"), bar=no_video_bar())


# ---- The tray: the menu that Windows draws, and the state that the tray and the window share.

TRAY_LINES = ("Off", "Auto", "On")

# state: (name, icon, tooltip of the icon, line with the bullet = the selected cell, view of the top bar or health)
TRAY_SYNC = [
    ("Auto", "auto", "fn8: auto, waits for a game", "Auto", "auto"),
    ("Auto, a game", "buffering", "fn8: buffering Valorant, 30 s, 20 MB", "Auto", "game"),
    ("On, a game", "buffering", "fn8: buffering Valorant, 30 s, 20 MB", "On", "game"),
    ("On, the desktop", "buffering", "fn8: buffering the desktop, 30 s, 20 MB", "On", "desktop"),
    ("Off", "off", "fn8: off", "Off", "off"),
    ("Saving", "saving", "fn8: saving clip", "Auto", "saving"),
    ("No video: fn8 restarts the buffer", "buffering", "fn8: no video from Valorant, restarting", "On", "restarting"),
    ("Error: the restart did not help", "error", "fn8: No video from Valorant", "On", "stalled"),
]

# state: the result of a click on Off, on Auto and on On. "" is the line with the bullet. Each other line takes a click.
TRAY_CLICKS = [
    ("Auto", ("Off: no game starts the buffer, until you select Auto or On", "", "On: fn8 records the desktop now")),
    ("Auto, a game", ("Off: the game stops, and no game starts the buffer", "", "On: the game records, and the desktop after it")),
    ("On, the desktop", ("Off: the recording stops", "Auto: the recording stops, and the next game starts it", "")),
    ("Off", ("", "Auto: the next game starts the buffer. A game that has focus starts it at once.", "On: fn8 records now")),
]


DIM = ' class="dim"'


def tray_menu_native(checked: str, highlights_line: str = "") -> str:
    """A picture of the tray menu of section 21.8. Windows draws the real menu, with its own font, colors and bullet.

    `checked`: the line of the group Buffer with the bullet. Each other line of the group takes a click.
    """
    start = 'style="justify-content: flex-start; gap: 8px"'
    cell = '<span style="flex: none; width: 8px; height: 8px{fill}"></span>'

    def label(text: str, content: bool = False) -> str:
        inner = data(text) if content else f"<span>{text}</span>"
        return f'<div class="menu-item" role="menuitem" tabindex="-1" aria-disabled="true" {start}>{cell.format(fill="")}{inner}</div>'

    def item(text: str) -> str:
        return f'<div class="menu-item" role="menuitem" tabindex="-1" {start}>{cell.format(fill="")}<span>{text}</span></div>'

    def radio(text: str) -> str:
        on = text == checked
        fill = "; background: currentColor" if on else ""
        return f'<div class="menu-item" role="menuitemradio" tabindex="-1" aria-checked="{"true" if on else "false"}" {start}>{cell.format(fill=fill)}<span>{text}</span></div>'

    separator = '<div class="menu-separator" role="separator"></div>'
    return (
        f'<div class="menu" role="menu" aria-label="Tray menu" data-tray-menu="{checked.lower()}">{label("fn8")}{label(highlights_line, True) if highlights_line else ""}{separator}'
        f'{item("Open fn8")}{separator}{label("Buffer")}{"".join(radio(line) for line in TRAY_LINES)}{separator}{item("Settings")}{item("Restart")}{item("Exit")}</div>'
    )


def tray_status(view: str) -> str:
    """The recorder status of the top bar for one row of the table of section 21.9."""
    if view in ("restarting", "stalled"):
        return health_status(view)
    if view == "saving":
        return f'<div class="status" data-state="saving" role="status" aria-label="Saving clip" title="Saving clip">{ico("state-saving")}<span>Saving</span></div>'
    state, source, icon, text, full = BUFFER_VIEWS[view]
    source_html = f' data-source="{source}"' if source else ""
    return f'<div class="status" data-state="{state}"{source_html} role="status" aria-label="{full}" title="{full}">{ico(icon)}{text}</div>'


def tray_menu_sheet() -> str:
    """The tray of section 21.8 and 21.9: the menu, the state that the tray and the window share, and each click."""

    def swatches(icon: str) -> str:
        return "".join(f'<span class="swatch swatch--{theme}"><img src="{tray_image(icon, 16)}" width="16" height="16" alt="{icon}, {theme} taskbar"></span>' for theme in ("dark", "light"))

    sync_head = "".join(doc("th", text) for text in ("State", "Tray icon", "Tooltip of the icon", "Bullet of the menu", "Status of the top bar", "Cells of the top bar"))
    sync_rows = "".join(
        f'<tr><td data-doc><b>{name}</b></td><td><div class="inline-control">{swatches(icon)}</div></td><td class="dim" data-doc data-tray-tip>{tooltip}</td>'
        f'<td data-doc>{bullet}</td><td><div style="display: flex">{tray_status(view)}</div></td><td>{buffer_cells(bullet)}</td></tr>'
        for name, icon, tooltip, bullet, view in TRAY_SYNC
    )
    click_head = "".join(doc("th", text) for text in ("State (the bullet)", "A click on Off", "A click on Auto", "A click on On"))
    click_rows = "".join(
        f"<tr><td data-doc><b>{name}</b></td>" + "".join(f'<td{"" if text else DIM} data-doc>{text or "The bullet"}</td>' for text in results) + "</tr>"
        for name, results in TRAY_CLICKS
    )
    item_head = "".join(doc("th", text) for text in ("Item", "A click"))
    item_rows = "".join(
        f"<tr><td data-doc><b>{name}</b></td><td data-doc>{result}</td></tr>"
        for name, result in (
            ("fn8", "No click: the title. With Save highlights on, the line of the highlights is below it (section 20.9)."),
            ("Open fn8", "Opens the window, or brings it to the front. A click on the icon and a double-click do the same."),
            ("Buffer: Off, Auto, On", "The bullet is the mode that you selected, the selected cell of the top bar. A click on a line selects that mode."),
            ("Settings", "Opens the window on Settings. It opens no file."),
            ("Restart", "Starts the recorder again. The window stays open, and the buffer starts empty."),
            ("Exit", "Ends the recorder and the window. An export that runs finishes first."),
        )
    )
    body = (
        doc("h1", "fn8 v2 tray: the menu, and one state in the tray and the window")
        + doc(
            "p",
            "The menu has the title fn8, Open fn8, the group Buffer with the lines Off, Auto and On, Settings, Restart and Exit. "
            "The long status text is in the tooltip of the icon, so the menu is narrow. Windows draws the real menu: these pictures show its items, not its font.",
            "sheet-lead",
        )
        + doc("h2", "The menu")
        + row(
            specimen("fn8 waits for a game", tray_menu_native("Auto")),
            specimen("A game records in Auto", tray_menu_native("Auto")),
            specimen("Off", tray_menu_native("Off")),
            specimen("With Save highlights on: the line of section 20.9", tray_menu_native("Auto", "Highlights: watching Valorant")),
        )
        + doc("h2", "Each item")
        + f'<table class="sheet-table"><thead><tr>{item_head}</tr></thead><tbody>{item_rows}</tbody></table>'
        + doc("h2", "One state in the tray and in the window")
        + f'<table class="sheet-table" style="max-width: none"><thead><tr>{sync_head}</tr></thead><tbody>{sync_rows}</tbody></table>'
        + doc("h2", "A click on a line of the group Buffer, and on a cell of the top bar")
        + f'<table class="sheet-table"><thead><tr>{click_head}</tr></thead><tbody>{click_rows}</tbody></table>'
        + doc("h2", "Question 4: the owner chose b, the same 3 cells in the window")
        + row(specimen("The top bar while a game records in Auto", f'<div style="width: 720px">{buffer_topbar("library", "game")}</div>'))
    )
    return page("Tray: menu", body, sheet=True)


def components_pc_check() -> str:
    """Each state of section 21 on one sheet."""

    def rows(label: str, content: str, room: int = 0, width: int = 640) -> str:
        return specimen(label, f'<div style="width: {width}px; padding-bottom: {room}px">{content}</div>')

    def bar(label: str, content: str) -> str:
        return row(specimen(label, f'<div style="width: 720px">{content}</div>'))

    def first_run_box(label: str, findings: list[tuple], state: str = "done") -> str:
        content = '<ul class="checks">' + check_row("ok", "Recorder") + check_row("ok", "Encoder", "h264_nvenc 1600x900 60 fps 4.94 Mbps") + pc_line(findings, state) + "</ul>"
        return specimen(label, f'<div style="display: flex; width: 480px">{content}</div>')

    levels = "".join(
        f'<tr><td>{pc_mark(level)}</td><td data-doc><b>{word}</b></td><td data-doc>{meaning}</td></tr>'
        for level, word, meaning in (
            ("blocks", "Blocks", "fn8 cannot record, or cannot save a clip, until the user fixes it"),
            ("may-affect", "May affect", "Clips work. The item can cost FPS, sound, quality or a clip."),
            ("info", "Info", "A fact about the PC. No action is necessary."),
        )
    )
    level_head = "".join(doc("th", text) for text in ("Mark", "Level", "Meaning"))
    body = (
        doc("h1", "fn8 v2 components: PC check and buffer health")
        + doc(
            "p",
            "Settings > PC check lists what fn8 found on this PC: other recorders, key conflicts, overlays, sound mixers, PC limits and anti-cheat software. "
            'Each finding has a level, a name, a short detail and a fix. Add "#light" to the address for the light theme.',
            "sheet-lead",
        )
        + doc("h2", "The 3 levels: a symbol and a fill, no hue")
        + f'<table class="sheet-table" style="max-width: 640px"><thead><tr>{level_head}</tr></thead><tbody>{levels}</tbody></table>'
        + doc("h2", "The row Last run")
        + row(rows("At rest: the time of the last run", pc_run_row()))
        + row(rows("A run is in progress: Running has the width of Run", pc_run_row("running")))
        + row(rows("The first run after the start of the app: no time yet", pc_run_row("first")))
        + row(rows("The last run was on a different day", pc_run_row(time="Sun 6 Dec · 23:58:10")))
        + row(rows("The tooltip", pc_run_row(tip_open=True), 56))
        + doc("h2", "The row Found and the list")
        + row(rows("7 findings: the most severe level first", pc_found(PC_FINDINGS)))
        + row(rows("A long name and a long detail: 22 and 30 characters show, and the title has the whole text", pc_found([PC_LONG, PC_FINDINGS[6]])))
        + row(rows("Nothing found", pc_found([])))
        + row(rows("No result yet", pc_found([], "first")))
        + row(rows("The tooltip of Found: what fn8 looks for", pc_found([], tip_open=True), 40))
        + row(rows("The tooltip of a finding is its fix", pc_found([PC_FINDINGS[3], PC_FINDINGS[4]], open_fix=0), 24))
        + row(rows("The check did not run: the tooltip is the error text", pc_failed_bar()))
        + doc("h2", "First run, step 1: the line PC check")
        + row(first_run_box("The check runs", [], "running"), first_run_box("Nothing found", []))
        + row(
            first_run_box("3 findings. Info findings do not show here, and Next stays on.", PC_FINDINGS_FIRST_RUN),
            first_run_box("7 findings: the 5 most severe show, and Settings has each one", [PC_DISK] + PC_FINDINGS),
        )
        + doc("h2", "Buffer health: the top bar")
        + bar("Video arrives: as before", buffer_topbar("library", "game", "On"))
        + bar("No video for 5 s: fn8 restarts the buffer once. On stays selected.", health_topbar("library", "restarting"))
        + bar("The restart did not help: the state Error with the reason. On stays selected: Retry asks for it again.", health_topbar("library", "stalled"))
        + row(rows("The info bar of the library in that state", no_video_bar(), 48, 720))
    )
    return page("Components: PC check and buffer health", body, sheet=True)


PAGES.update(
    {
        "settings-pc-check": ("Settings: PC check", "7 findings in 3 levels, and the fix of the first one", settings_pc_check),
        "settings-pc-check-clear": ("Settings: PC check, nothing found", "The empty state", settings_pc_check_clear),
        "settings-pc-check-running": ("Settings: PC check, run in progress", "The button reads Running, and the last findings stay", settings_pc_check_running),
        "first-run-1-pc": ("First run 1: PC check", "The line PC check with 3 findings, and Next stays on", first_run_1_pc),
        "first-run-1-pc-clear": ("First run 1: PC check, nothing found", "3 check marks", first_run_1_pc_clear),
        "buffer-restarting": ("Buffer: no video, fn8 restarts", "The buffer is on and gets no video", buffer_restarting),
        "buffer-no-video": ("Buffer: no video, error", "The restart did not help: the reason, Retry and PC check", buffer_no_video),
        "tray-menu": ("Tray: menu", "The new menu, each click, and one state in the tray and the window", tray_menu_sheet),
        "components-pc-check": ("Components: PC check and buffer health", "Each state of the rows, the list, the first run and the top bar", components_pc_check),
    }
)


# ---------------------------------------------------------------- speakers (section 22, WP-D17)

# The subtitles know who speaks. The Mic track is the owner. fn8 splits the one Discord track by voice into 6
# speakers at most, so a clip has 7 speakers at most. The tab Subtitles of the right panel is a workspace: its
# timeline has one lane for each speaker, and the video and the sound lanes fold to one thin row.
# Each name, each word, each time and each color below is invented: build.py reads no sound and runs no model.
# The user is Sam. The styles of this section are at the end of components.css.
#
# The color of a speaker is content of the video, as the colors of section 18: it shows on the picture and in the
# swatches of the speaker. In the UI, a speaker is its number, its name and its lane, not a hue.

TIP_SPEAKERS = "Each lane has the lines of one speaker, and the keys 1 to 7 move the selected line."
TIP_SPEAKER_KEYS = "A key from 1 to 7 moves the selected line to that speaker, and New adds a speaker."
TIP_SPEAKER = "fn8 keeps the voice of a speaker with a name on this PC, so the name comes back."
TIP_SPEAKER_LIMIT = "fn8 found 9 voices, so the lines of the 2 shortest voices went to the nearest voice."
TIP_NOT_SPLIT = "All Discord lines have one speaker, because fn8 did not split the voices of this clip yet."
# The voice model of the engine (WP-SB4, measured): 36.6 MB to download, 35.6 MB on the disk.
VOICE_MODEL_DOWNLOAD = "36.6"
VOICE_MODEL_DISK = "35.6"
TIP_VOICE_MODEL = f"The voice model is a file of {VOICE_MODEL_DOWNLOAD} MB that finds who speaks, and fn8 downloads it after a click."
TIP_VOICE_MODEL_READY = "The voice model runs on this PC, and Remove gives the disk space back."
TIP_REMEMBER = "fn8 keeps a voice print for each speaker with a name on this PC, and no voice leaves it."
TIP_VOICES = "A voice gives a speaker its name in the next clip, and Remove deletes its voice print."

# The color of each speaker at the start, by its number. Each color is light, so the black edge of the text reads
# on a game picture, and no color is the default highlight color (Yellow). check.py measures both.
SPEAKER_COLORS = [
    ("White", "#FFFFFF"),
    ("Cyan", "#33E0FF"),
    ("Green", "#5CFF5C"),
    ("Pink", "#FF5CCD"),
    ("Orange", "#FF9A3D"),
    ("Violet", "#B8A1FF"),
    ("Red", "#FF4D4D"),
]
SPEAKER_LIMIT = 7  # the owner and 6 Discord voices
SLOT_STEP = 1.6  # the upper of 2 lines is this many text heights above the lower line

# Heights in px. A folded speaker lane, an unfolded speaker lane, and the thin row of the video and the sound lanes.
SPEAKER_LANE = 24
SPEAKER_LANE_UNFOLDED = 44
CLIP_ROW = 20
# The room that the player and the timeline share in a window of 1280 x 800 (measured in editor.html: 352 + 232).
EDITOR_ROOM = 584

SOURCE_NAMES = {"mic": "Mic", "discord": "Discord", "mix": "Mix"}


def speaker(number: int, name: str = "", source: str = "discord", recognized: bool = False, hidden: bool = False, color: str = "") -> dict:
    """One speaker of a clip. `number`: 1 to 7, and its key. `source`: the track of its voice.

    `recognized`: fn8 took the name from a voice that it remembers. `hidden`: its lines do not show on the video.
    """
    return {
        "number": number,
        "name": name or f"Speaker {number}",
        "source": source,
        "recognized": recognized,
        "hidden": hidden,
        "color": color or SPEAKER_COLORS[number - 1][1],
    }


# The clip `Team wipe` (Overwatch 2, 30 s): the owner and 6 Discord voices. A line: (start, end, text, speaker).
# Lines of 2 speakers overlap 5 times. The lines of one speaker never overlap.
TEAM_SPEAKERS = [
    speaker(1, "You", "mic"),
    speaker(2, "Mira", recognized=True),
    speaker(3, "Jonas", recognized=True),
    speaker(4),
    speaker(5, "Kai"),
    speaker(6),
    speaker(7),
]
TEAM_LINES = [
    (0.8, 2.0, "they are coming left", 2),
    (2.4, 3.6, "I have ult ready", 3),
    (3.9, 4.9, "wait for my call", 1),
    (5.2, 6.3, "healer is behind us", 4),
    (5.9, 7.0, "turn around, turn around", 5),
    (7.6, 8.4, "go now", 1),
    (8.6, 10.2, "pull them in, pull them in", 2),
    (9.4, 10.6, "I am going in", 1),
    (10.9, 11.8, "tank is one shot", 6),
    (12.0, 12.8, "got one", 3),
    (12.6, 13.6, "two down", 7),
    (14.0, 15.1, "three, that is three", 2),
    (15.4, 16.2, "one more on point", 5),
    (16.5, 17.4, "four", 1),
    (17.2, 18.6, "he got four, he got four", 4),
    (19.0, 19.9, "last one is top", 6),
    (20.3, 21.2, "got him", 1),
    (21.4, 22.8, "team wipe, no way", 2),
    (22.3, 23.4, "that was all of them", 3),
    (24.0, 24.9, "nice pull", 7),
    (25.4, 26.3, "clip that", 5),
    (26.9, 27.8, "already did", 1),
]
TEAM_UNSURE = (11, 20)  # the lines whose speaker fn8 is not sure of
TEAM_AT = 9.8  # the playhead: lines 7 and 8 show at the same time
TEAM_LINE = 7
TEAM = dict(
    clip_title="Team wipe",
    meta="Overwatch 2 · Sat 5 Dec, 21:14 · 0:30 · 1600 x 900 · 60 fps",
    clip_badge=badge("18.6", "20 MB"),
    scene="overwatch footage--hud",
    file="Overwatch 2 2026-12-05 21-14-08.mp4",
    length="30.0 s",
    length_title="Selection: 0:00.0 to 0:30.0",
)

# The clip `Flick` of section 18: the split found 1 voice in the Discord track.
FLICK_SPEAKERS = [speaker(1, "You", "mic"), speaker(2)]
FLICK_SPOKEN = [(first, last, text, 1 if track == "mic" else 2) for first, last, text, track in FLICK_LINES]

# The clip `Ninja defuse` (Valorant, 30 s) has a Game track and a Mic track, and no Discord track.
SOLO_SPEAKERS = [speaker(1, "You", "mic")]
SOLO_LINES = [
    (2.1, 3.0, "one on site", 1),
    (6.4, 7.6, "he does not hear me", 1),
    (11.8, 12.6, "spike is down", 1),
    (17.5, 18.9, "stick it, stick it", 1),
    (24.2, 25.3, "ninja defuse, no way", 1),
]
SOLO = dict(
    clip_title="Ninja defuse",
    meta="Valorant · Thu 3 Dec, 22:40 · 0:30 · 1600 x 900 · 60 fps",
    clip_badge=badge("17.9", "20 MB"),
    scene="valorant footage--hud",
    file="Valorant 2026-12-03 22-40-51.mp4",
    length="30.0 s",
    length_title="Selection: 0:00.0 to 0:30.0",
)
SOLO_TRACKS = [("game", 0, False), ("mic", 0, False)]

# The old clip `Widow 4k` of section 18 has one Mix track. The split runs on it, and the voice of the owner is
# one of its speakers: fn8 recognized it, so that speaker has the number 1 and the name `You`.
WIDOW_SPEAKERS = [speaker(1, "You", "mix", recognized=True), speaker(2, source="mix"), speaker(3, source="mix")]
WIDOW_SPOKEN = [(first, last, text, number) for (first, last, text, _), number in zip(WIDOW_LINES, (2, 3, 2, 1, 1, 1, 2, 1))]
WIDOW = dict(
    clip_title="Widow 4k",
    meta="Overwatch 2 · Wed 2 Dec, 22:10 · 0:30 · 1600 x 900 · 60 fps",
    clip_badge=badge("18.8", "20 MB"),
    scene="overwatch footage--hud",
    file="Overwatch 2 2026-12-02 22-10-17.mp4",
    length="30.0 s",
    length_title="Selection: 0:00.0 to 0:30.0",
)
MIX_TRACKS = [("mix", 0, False)]

SPEAKER_KEYS = [("1-7", "Speaker") if item == ("1-4", "Target") else item for item in SUBTITLE_KEYS]
SPEAKER_KEYS[SPEAKER_KEYS.index(("J", "Join lines")) + 1 : SPEAKER_KEYS.index(("J", "Join lines")) + 1] = [("H", "Hide speaker"), ("Shift+H", "Show only")]

# The More menu of the list of the lines.
SPEAKER_LINES_MENU = [("Split voices", "", ""), ("Reset style", "", ""), None, ("Remove subtitles", "", "")]

# The voices that fn8 remembers: (name, clips with that voice, the day of the last clip).
VOICES = [("You", 41, "Today"), ("Mira", 14, "Sat 5 Dec"), ("Jonas", 9, "Sat 5 Dec"), ("Kai", 1, "Sat 5 Dec"), ("Lena", 3, "Tue 1 Dec")]


def spk_cell(number: int, state: str = "") -> str:
    """The number of a speaker in a small frame: its mark in the UI, and its key. `state`: "is-unsure"."""
    return f'<span class="spk-cell{" " + state if state else ""}" data-content>{number}</span>'


def voice_mark(name: str) -> str:
    """fn8 took the name of this speaker from a voice that it remembers."""
    return f'<span class="voice-mark" role="img" aria-label="Recognized" title="fn8 recognized the voice of {escape(name)}">{ico("voice")}</span>'


def by_number(speakers: list[dict], number: int) -> dict:
    return next(who for who in speakers if who["number"] == number)


def speech_levels(spans: list[tuple[float, float]], seconds: float, seed: str, level: float = -15.0) -> list[tuple[float, float]]:
    """The peak level and the average level of a voice that speaks in `spans`. The same on each run."""
    noise = random.Random(seed)
    levels = []
    for index in range(WAVE_COLUMNS):
        at = (index + 0.5) / WAVE_COLUMNS * seconds
        if not any(first <= at < last for first, last in spans) or noise.random() < 0.16:
            levels.append((SILENCE, SILENCE))
            continue
        rms = level - noise.uniform(0, 9)
        levels.append((min(rms + noise.uniform(5, 9), -1.0), rms))
    return levels


def speech_spans(lines: list[tuple], numbers: set[int]) -> list[tuple[float, float]]:
    """The times in which the speakers `numbers` speak: a line ends 0.3 s after its last word."""
    return [(first, max(first + 0.2, last - 0.3)) for first, last, _, number in lines if number in numbers]


def clip_levels(speakers: list[dict], lines: list[tuple], seconds: float) -> dict[str, list[tuple[float, float]]]:
    """The levels of the sound lanes of a clip, in line with its lines."""
    levels = {"game": track_levels("game")}
    for source in ("discord", "mic", "mix"):
        numbers = {who["number"] for who in speakers if who["source"] == source}
        if numbers:
            levels[source] = speech_levels(speech_spans(lines, numbers), seconds, f"fn8 {source} {len(lines)}", -13.0 if source == "mic" else -17.0)
    return levels


def line_slots(speakers: list[dict], lines: list[tuple]) -> dict[int, str]:
    """The slot of each line that shows at the same time as a different line: "lower" or "upper".

    The rule of section 22.8: a line takes the lower slot if it is free, else the upper slot, and it stays there.
    A line of a hidden speaker takes no slot. A line that shows alone is not in the result.
    """
    hidden = {who["number"] for who in speakers if who["hidden"]}
    slots: dict[int, str] = {}
    busy = {"lower": 0.0, "upper": 0.0}
    for index, (first, last, _, number) in enumerate(lines, 1):
        if number in hidden:
            continue
        slot = next((name for name in ("lower", "upper") if busy[name] <= first), "")
        if slot:
            slots[index] = slot
            busy[slot] = last
    together = {
        index
        for index in slots
        for other in slots
        if index != other and lines[index - 1][0] < lines[other - 1][1] and lines[other - 1][0] < lines[index - 1][1]
    }
    return {index: slot for index, slot in slots.items() if index in together}


def speaker_lane(
    who: dict,
    lines: list[tuple],
    seconds: float,
    selected: int = 0,
    current: bool = False,
    unfolded: bool = False,
    unsure: tuple[int, ...] = (),
    rename: tuple[str, str] | None = None,
    drag: tuple[int, int] | None = None,
) -> str:
    """The lane of one speaker: its head and one bar for each of its lines.

    `selected`: the number of the selected line. `current`: the right panel shows this speaker. `unfolded`: the lane
    is high and shows the voice below the bars. `rename`: the user types the name: the text before and after the
    caret. `drag`: the user drags a line to a different lane: (the line, the speaker of the lane below the pointer).
    """

    def percent(value: float) -> str:
        return f"{value / seconds * 100:.3f}%"

    number, name, hidden = who["number"], escape(who["name"]), who["hidden"]
    own = [(index, line) for index, line in enumerate(lines, 1) if line[3] == number]
    bars = ""
    for index, (first, last, text, _) in own:
        chosen = index == selected
        moving = drag is not None and drag[0] == index
        state = (" is-selected" if chosen else "") + (" is-moving" if moving else "")
        state += " is-off" if hidden else " is-unsure" if index in unsure else ""
        note = ". This speaker is hidden." if hidden else ". fn8 is not sure of the speaker." if index in unsure else ""
        bars += (
            f'<button class="text-bar sub-bar{state}" type="button" data-line="{index}" style="left: {percent(first)}; width: {percent(last - first)}" '
            f'aria-label="Line {index}: {escape(text)}" title="{clock(first)} to {clock(last)} · {escape(text)}{note}"{CURRENT if chosen else ""}></button>'
        )
        if chosen and not moving:
            bars += "".join(
                f'<div class="sub-end" role="slider" tabindex="0" aria-label="{label}" aria-valuemin="0" aria-valuemax="{seconds:g}" '
                f'aria-valuenow="{value:g}" aria-valuetext="{clock(value)}" style="left: {percent(value)}"></div>'
                for label, value in (("Line start", first), ("Line end", last))
            )
    if drag is not None and drag[1] == number:
        first, last = lines[drag[0] - 1][:2]
        bars += f'<div class="sub-drop" style="left: {percent(first)}; width: {percent(last - first)}"></div>'

    fold_word = "Fold" if unfolded else "Unfold"
    fold = (
        f'<button class="fold-btn" type="button" aria-expanded="{"true" if unfolded else "false"}" aria-label="{fold_word} {name}" '
        f'title="{fold_word}">{ico("unfold" if unfolded else "fold")}</button>'
    )
    if rename is None:
        name_html = f'<button class="spk-name" type="button" title="{name}: Enter or a double-click changes the name" data-content>{name}</button>'
    else:
        name_html = (
            f'<span class="spk-rename" role="textbox" tabindex="0" aria-label="Name of speaker {number}" data-content>'
            f'{escape(rename[0])}<i class="caret"></i>{escape(rename[1])}</span>'
        )
    mark = voice_mark(who["name"]) if who["recognized"] and rename is None else ""
    hide = (
        f'<button class="spk-hide" type="button" aria-pressed="{"true" if hidden else "false"}" aria-label="Hide {name}" '
        f'title="{"Show" if hidden else "Hide"} {name} on the video (H)">{ico("subs-off" if hidden else "subs")}</button>'
    )
    head = f'<div class="spk-row">{fold}{spk_cell(number)}{name_html}{mark}{hide}</div>'
    wave = ""
    if unfolded:
        count = f"{len(own)} line" + ("" if len(own) == 1 else "s")
        head += f'<div class="spk-row spk-row--data">{data(count)}{data(SOURCE_NAMES[who["source"]])}</div>'
        levels = speech_levels(speech_spans(lines, {number}), seconds, f"fn8 speaker {number} {name}")
        wave = (
            f'<svg class="spk-wave" viewBox="0 0 {WAVE_COLUMNS} 100" preserveAspectRatio="none" role="img" aria-label="Voice of {name}">'
            f'<path class="wave-peak" d="{wave_path([peak for peak, _ in levels])}"/>'
            f'<path class="wave-rms" d="{wave_path([rms for _, rms in levels])}"/></svg>'
        )
    classes = (
        (" is-unfolded" if unfolded else "")
        + (" is-hidden" if hidden else "")
        + (" is-current" if current else "")
        + (" is-target" if drag is not None and drag[1] == number else "")
    )
    return (
        f'<div class="tl-row tl-row--speaker{classes}" role="group" aria-label="Speaker {number}: {name}" data-speaker="{number}">'
        f'<div class="tl-head spk-head">{head}</div><div class="tl-body">{bars}{wave}</div></div>'
    )


def workspace_lanes(speakers: list[dict], lines: list[tuple]) -> list[dict]:
    """The speakers that have a lane: a speaker with no line has none."""
    return [who for who in speakers if any(line[3] == who["number"] for line in lines)]


def workspace_height(speakers: list[dict], lines: list[tuple], unfolded: tuple[int, ...], clip_unfolded: bool, tracks: list[tuple]) -> int:
    """The height of the timeline of the workspace in px, with the times of the handles."""
    lanes = sum(SPEAKER_LANE_UNFOLDED if who["number"] in unfolded else SPEAKER_LANE for who in workspace_lanes(speakers, lines))
    clip = 56 + 44 * len(tracks) if clip_unfolded else CLIP_ROW
    return 20 + lanes + clip + 24


def speaker_timeline(
    seconds: int,
    scene: str,
    speakers: list[dict],
    lines: list[tuple],
    playhead: float,
    selected: int = 0,
    chosen: int = 0,
    unfolded: tuple[int, ...] = (),
    clip_unfolded: bool = False,
    tracks: list[tuple[str, int, bool]] | None = None,
    unsure: tuple[int, ...] = (),
    rename: tuple[int, str, str] | None = None,
    drag: tuple[int, int] | None = None,
    extra: str = "",
) -> str:
    """The timeline of the workspace Subtitles: the ruler, one lane for each speaker, then the video and the sound lanes.

    `chosen`: the speaker that the user selected by its lane (no line is selected). `unfolded`: the speakers with a
    high lane. `clip_unfolded`: the video and the sound lanes have their height of section 6, else they are 1 thin row.
    `rename`: (speaker, text before the caret, text after it). `extra`: an open list at a lane (a mockup only).
    """

    def percent(value: float) -> str:
        return f"{value / seconds * 100:.3f}%"

    tracks = TRACKS if tracks is None else tracks
    lanes = workspace_lanes(speakers, lines)
    current = chosen or (lines[selected - 1][3] if selected else 0)
    labels = "".join(f'<span style="left: {percent(tick)}" data-content>{tick // 60}:{tick % 60:02d}</span>' for tick in range(0, seconds, 10))
    rows = (
        f'<div class="tl-row tl-row--ruler"><div class="tl-head"><span class="label">Speakers</span>{help_tip("Speakers", TIP_SPEAKERS)}'
        f'{data(str(len(lanes)), "tl-head-data")}</div><div class="tl-body ruler" aria-hidden="true">{labels}</div></div>'
    )
    top = 20
    for who in lanes:
        number = who["number"]
        rows += speaker_lane(
            who,
            lines,
            seconds,
            selected,
            number == current,
            number in unfolded,
            unsure,
            rename[1:] if rename is not None and rename[0] == number else None,
            drag,
        )
        top += SPEAKER_LANE_UNFOLDED if number in unfolded else SPEAKER_LANE
    frames = f'<div class="frame"><div class="footage footage--{scene}"></div></div>' * 12
    fold_word = "Fold" if clip_unfolded else "Unfold"
    fold = (
        f'<button class="fold-btn" type="button" aria-expanded="{"true" if clip_unfolded else "false"}" aria-label="{fold_word} video and sound" '
        f'title="{fold_word} the video and the sound lanes">{ico("unfold" if clip_unfolded else "fold")}</button>'
    )
    count = f"{len(tracks)} track" + ("" if len(tracks) == 1 else "s")
    rows += (
        f'<div class="tl-row tl-row--video tl-row--clip" role="group" aria-label="Video and sound"><div class="tl-head">{fold}<span class="label">Video</span>'
        f'{"" if clip_unfolded else data(count, "tl-head-data")}</div><div class="tl-body filmstrip">{frames}</div></div>'
    )
    if clip_unfolded:
        levels = clip_levels(speakers, lines, seconds)
        rows += "".join(lane(kind, number, [(0, seconds)], seconds, gain, muted, levels.get(kind)) for number, (kind, gain, muted) in enumerate(tracks, 1))
    marks = (
        '<div class="kept" style="left: 0.000%; width: 100.000%"></div>'
        '<div class="selection" style="left: 0.000%; right: 0.000%">'
        f'<div class="handle handle--start" role="slider" tabindex="0" aria-label="Clip start" aria-valuemin="0" aria-valuemax="{seconds}" '
        f'aria-valuenow="0" aria-valuetext="{clock(0)}"></div>'
        f'<div class="handle handle--end" role="slider" tabindex="0" aria-label="Clip end" aria-valuemin="0" aria-valuemax="{seconds}" '
        f'aria-valuenow="{seconds:g}" aria-valuetext="{clock(seconds)}"></div>'
        f'{data(clock(0), "handle-label handle-label--start")}{data(clock(seconds), "handle-label handle-label--end")}</div>'
        f'<div class="playhead" style="left: {percent(playhead)}"></div>'
    )
    return (
        f'<div class="timeline timeline--workspace" data-workspace="subtitles" data-clip-lanes="{"unfolded" if clip_unfolded else "folded"}" '
        f'style="--seconds: {seconds}; --tl-top: {top}px">{rows}<div class="tl-over">{marks}</div>{extra}</div>'
    )


def line_tools(speakers: list[dict], lines: list[tuple], selected: int = 0, split: bool = False) -> str:
    """The tools row of the workspace: the actions of the selected line, and the cells that move it to a speaker."""
    line = lines[selected - 1] if selected else None
    off = "" if line else " disabled"
    later = line is not None and any(other[3] == line[3] and other[0] > line[0] for other in lines)
    cut = button("Split", "Shift+Enter", attrs='title="Split this line at the caret (Shift+Enter)"' + ("" if line and split else " disabled"))
    glue = button("Join", "J", attrs='title="Join with the next line of this speaker (J)"' + ("" if later else " disabled"))
    remove = button("Remove", "X", attrs='title="Remove this line (X)"' + off)
    cells = "".join(
        f'<button class="segment" type="button" role="radio" aria-checked="{"true" if line and line[3] == who["number"] else "false"}" '
        f'aria-label="Speaker {who["number"]}: {escape(who["name"])}" title="Move the line to {escape(who["name"])} ({who["number"]})"{off}>{who["number"]}</button>'
        for who in speakers
    )
    free = next((number for number in range(1, SPEAKER_LIMIT + 1) if all(who["number"] != number for who in speakers)), 0)
    new_title = f"Move the line to a new speaker ({free})" if free else "A clip has 7 speakers at most"
    new = button("New", attrs=f'title="{new_title}"' + ("" if line and free else " disabled"))
    span = data(f"{clock(line[0])} · {line[1] - line[0]:.1f} s", "sub-range") if line else ""
    return (
        '<div class="tools tools--lines" role="toolbar" aria-label="Line">'
        + cut
        + glue
        + remove
        + f'<div class="tool-group"><span class="label">Speaker</span>{help_tip("Speaker", TIP_SPEAKER_KEYS)}'
        + f'<div class="segmented segmented--keys" role="radiogroup" aria-label="Speaker of this line">{cells}</div>{new}</div>'
        + f'<div class="tools-end">{span}{button("Undo", "Ctrl+Z")}</div></div>'
    )


def speaker_style(style: str = "line", size: str = "M", font: str = SUB_FONT, highlight: str = SUB_YELLOW, position: str = "") -> str:
    """The style of the subtitles of a clip with speakers: the rows of section 18.8 with no row Color.

    The color of the text is the color of each speaker (speaker_block).
    """

    def row(name: str, control: str, tip: str = "", title: str = "") -> str:
        title_html = f' title="{title}"' if title else ""
        return (
            f'<div class="sub-name"{title_html}><span class="label">{name}</span>{help_tip(name, tip, _sub_tip) if tip else ""}</div>'
            f'<div class="sub-control">{control}</div>'
        )

    pop = style == "pop"
    return (
        f'<div class="sub-style" role="group" aria-label="Style" data-style="{style}">'
        + row("Style", segmented(["Line", "Word pop"], "Word pop" if pop else "Line", "Style"), TIP_SUB_STYLE)
        + row("Size", segmented(["S", "M", "L"], size, "Size"))
        + row("Font", select(font, "Font"))
        + row("Highlight", color_control("Highlight", SUB_COLORS, highlight, disabled=not pop), title="The color of the current word in Word pop")
        + row("Position", data(position or f"50% · {SUB_DEFAULT_Y[style]}%"), TIP_SUB_POSITION)
        + "</div>"
    )


# The color wheel of a color control (section 22.19, question 3): 24 hues of 15 degrees and 6 rings of lightness with full
# saturation, White in the middle. Each cell has straight edges. The UI has the same wheel (ui/src/lib/wheel.ts).
WHEEL_HUES = 24
WHEEL_RINGS = [90, 80, 70, 60, 50, 40]
WHEEL_MIDDLE = 0.16


def hsl_hex(hue: float, saturation: float, lightness: float) -> str:
    """`#RRGGBB` of a hue in degrees, a saturation and a lightness from 0 to 1."""
    a = saturation * min(lightness, 1 - lightness)

    def part(n: int) -> str:
        k = (n + hue / 30) % 12
        value = lightness - a * max(-1, min(k - 3, 9 - k, 1))
        return f"{math.floor(value * 255 + 0.5):02X}"

    return f"#{part(0)}{part(8)}{part(4)}"


def wheel_color(hue: int, ring: int) -> str:
    """The color of a cell of the wheel. `ring` -1: the white middle."""
    return "#FFFFFF" if ring < 0 else hsl_hex(hue * 360 / WHEEL_HUES, 1, WHEEL_RINGS[ring] / 100)


def wheel_path(hue: int, ring: int) -> str:
    """The shape of a cell in a box of 100 x 100: straight lines only."""

    def point(radius: float, angle: float) -> str:
        rad = math.radians(angle)
        return f"{50 + 50 * radius * math.sin(rad):.2f} {50 - 50 * radius * math.cos(rad):.2f}"

    step = 360 / WHEEL_HUES
    if ring < 0:
        return "M" + "L".join(point(WHEEL_MIDDLE, (index - 0.5) * step) for index in range(WHEEL_HUES)) + "Z"
    width = (1 - WHEEL_MIDDLE) / len(WHEEL_RINGS)
    inner, outer = WHEEL_MIDDLE + width * ring, WHEEL_MIDDLE + width * (ring + 1)
    first, last = (hue - 0.5) * step, (hue + 0.5) * step
    return f"M{point(inner, first)}L{point(outer, first)}L{point(outer, last)}L{point(inner, last)}Z"


# Each cell of the wheel: the white middle, then each ring from the middle out.
WHEEL_CELLS = [(0, -1)] + [(hue, ring) for ring in range(len(WHEEL_RINGS)) for hue in range(WHEEL_HUES)]
# The color of the wheel in the mockup editor-speakers-wheel: the hue 195 in the ring of 80% lightness.
WHEEL_SAMPLE = wheel_color(13, 1)


def wheel_pop(name: str, value: str) -> str:
    """The popover of the wheel: the cells, the frame of the color now, the preview square, the value and Done.

    Only the cells and the preview square have a hue: they are content of the video, as the fill of a swatch.
    """
    cell = next((cell for cell in WHEEL_CELLS if wheel_color(*cell) == value), None)
    paths = "".join(f'<path class="wheel-cell" d="{wheel_path(hue, ring)}" style="fill: {wheel_color(hue, ring)}"/>' for hue, ring in WHEEL_CELLS)
    now = f'<path class="wheel-now" d="{wheel_path(*cell)}"/>' if cell else ""
    focus = cell or (0, len(WHEEL_RINGS) - 1)
    done = button("Done", attrs='title="Close the wheel (Enter)"')
    text = "White" if focus[1] < 0 else f"Hue {focus[0] * 360 // WHEEL_HUES} · {WHEEL_RINGS[focus[1]]}%"
    return (
        f'<div class="wheel-pop" role="dialog" aria-label="Wheel: {escape(name)}" tabindex="-1">'
        f'<svg class="wheel-face" viewBox="0 0 100 100" role="slider" tabindex="0" aria-label="Hue and lightness" aria-valuemin="0" aria-valuemax="345" '
        f'aria-valuenow="{focus[0] * 15}" aria-valuetext="{text}">{paths}{now}</svg>'
        f'<div class="wheel-side"><span class="wheel-preview" role="img" aria-label="Preview" style="background-color: {value}"></span>'
        f'{data(value, "wheel-value")}{data(text, "wheel-value") if cell else ""}{done}</div></div>'
    )


def wheel_button(disabled: bool = False, pop: str = "") -> str:
    """The button Wheel at the end of the swatches. `pop`: the open popover of the wheel."""
    expanded = "true" if pop else "false"
    off = " disabled" if disabled else ""
    return (
        f'<span class="menu-anchor"><button class="btn wheel-btn" type="button" aria-haspopup="dialog" aria-expanded="{expanded}" '
        f'title="Any color on a wheel"{off}>Wheel</button>{pop}</span>'
    )


def color_control(name: str, colors: list[tuple[str, str]], value: str, disabled: bool = False, speakers: bool = False, pop: str = "") -> str:
    """A color control of section 22 (the color of a speaker, Highlight): the swatches and the button Wheel in 1 row,
    and the hex field below them. A swatch is checked if it has the color now. `pop`: the open popover of the wheel.
    """
    off = " disabled" if disabled else ""
    cells = "".join(
        f'<button class="sub-swatch" type="button" role="radio" aria-checked="{"true" if color == value else "false"}" aria-label="{label}" '
        f'title="{label} · {color}"{off}><i style="background: {color}"></i></button>'
        for label, color in colors
    )
    group = (' aria-disabled="true"' if disabled else "") + (" data-speaker-colors" if speakers else "")
    return (
        f'<div class="color-control"><div class="sub-colors" role="radiogroup" aria-label="{name}"{group}>{cells}</div>{wheel_button(disabled, pop)}'
        f'<input class="input sub-hex" type="text" value="{value}" maxlength="7" aria-label="{name} as a hex value"{off}></div>'
    )


def speaker_block(who: dict, more: str = "", wheel: bool = False) -> str:
    """The speaker of the selection in the right panel: its number, its name, its color, and the voice that fn8 recognized.

    `wheel`: the popover of the wheel of its color is open.
    """
    name = escape(who["name"])
    voice = ""
    if who["recognized"]:
        wrong = f'<button class="btn" type="button" title="This voice is not {name}">Not {data(name)}</button>'
        voice = f'<div class="panel-row spk-voice">{voice_mark(who["name"])}<span>Recognized</span>{wrong}</div>'
    pop = wheel_pop(f"Color of {who['name']}", who["color"]) if wheel else ""
    palette = color_control("Color", SPEAKER_COLORS, who["color"], speakers=True, pop=pop)
    return (
        f'<div class="spk-block" role="group" aria-label="Speaker" data-speaker="{who["number"]}">'
        f'<div class="panel-row"><span class="label">Speaker</span>{help_tip("Speaker", TIP_SPEAKER, _sub_tip)}{spk_cell(who["number"])}'
        f'<button class="spk-name" type="button" title="{name}: Enter or a double-click changes the name" data-content>{name}</button>'
        f'<div class="spk-block-end">{more or icon_button("more", "More", attrs=OPENS_MENU)}</div></div>'
        f'<div class="panel-row" title="The color of the lines of {name}"><span class="label">Color</span><div class="spk-block-end">{palette}</div></div>'
        f"{voice}</div>"
    )


def filter_lines(lines: list[tuple], filter_by: int, unsure: tuple[int, ...]) -> list[int]:
    """The numbers of the lines that the list shows. `filter_by`: 0 (all), -1 (unsure) or the number of a speaker."""
    return [index for index, line in enumerate(lines, 1) if filter_by == 0 or (filter_by == -1 and index in unsure) or line[3] == filter_by]


def filter_menu(speakers: list[dict], lines: list[tuple], filter_by: int, unsure: tuple[int, ...], active: int = 0) -> str:
    """The list of the filter: All, Unsure, then each speaker that has a line, each with its count."""

    def item(value: int, label: str) -> str:
        checked = ' aria-checked="true"' if value == filter_by else ""
        return (
            f'<div class="menu-item{" is-active" if value == active else ""}" role="menuitemradio" tabindex="-1"{checked}>'
            f'<span class="spk-item">{label}</span>{data(str(len(filter_lines(lines, value, unsure))), "hint")}</div>'
        )

    rows = item(0, "<span>All</span>") + (item(-1, "<span>Unsure</span>") if unsure else "") + '<div class="menu-separator" role="separator"></div>'
    rows += "".join(item(who["number"], spk_cell(who["number"]) + data(escape(who["name"]))) for who in workspace_lanes(speakers, lines))
    return f'<div class="menu menu--list" role="menu" aria-label="Lines of">{rows}</div>'


def speaker_list(
    speakers: list[dict],
    lines: list[tuple],
    selected: int = 0,
    filter_by: int = 0,
    unsure: tuple[int, ...] = (),
    tag: str = "",
    more: str = "",
) -> str:
    """The lines of a clip with speakers: each row has the start, the cell of its speaker and the words."""
    shown = filter_lines(lines, filter_by, unsure)
    hidden = {who["number"] for who in speakers if who["hidden"]}
    rows = ""
    for index in shown:
        first, last, text, number = lines[index - 1]
        chosen = index == selected
        off = number in hidden
        who = by_number(speakers, number)
        doubt = index in unsure and not off
        note = ". This speaker is hidden." if off else ". fn8 is not sure of the speaker." if doubt else ""
        rows += (
            f'<li class="sub-row{" is-off" if off else ""}" role="option" aria-selected="{"true" if chosen else "false"}" tabindex="{"0" if chosen else "-1"}" '
            f'data-line="{index}" data-speaker="{number}" title="{clock(first)} to {clock(last)} · {escape(who["name"])}{note}">'
            f'{data(clock(first), "sub-time")}{spk_cell(number, "is-unsure" if doubt else "")}{data(escape(text), "sub-text")}</li>'
        )
    count = str(len(lines)) if filter_by == 0 else f"{len(shown)}/{len(lines)}"
    if filter_by > 0:
        value = spk_cell(filter_by) + data(escape(by_number(speakers, filter_by)["name"]))
    else:
        value = "<span>Unsure</span>" if filter_by else "<span>All</span>"
    filter_html = ""
    if len(workspace_lanes(speakers, lines)) > 1:
        filter_html = (
            f'<button class="select spk-filter" type="button" aria-haspopup="listbox" aria-label="Lines of" data-filter="{filter_by}" '
            f'title="Show the lines of one speaker"><span class="spk-item">{value}</span>{ico("down")}</button>'
        )
    tag_html = f'<span class="kind-tag" title="From the mixed sound">{tag}</span>' if tag else ""
    tip = TIP_SUB_LINES_MIX if tag else TIP_SUB_LINES
    return (
        f'<div class="sub-head"><span class="label">Lines</span>{data(count, "sub-count")}{tag_html}{help_tip("Lines", tip, _sub_tip)}'
        f'<div class="sub-head-end">{filter_html}{more or icon_button("more", "More", attrs=OPENS_MENU)}</div></div>'
        f'<ul class="sub-list sub-list--speakers" role="listbox" aria-label="Lines">{rows}</ul>'
    )


def speaker_menu(who: dict, active: str = "") -> str:
    """The More menu of a speaker. Merge into opens the list of the other speakers."""
    name = escape(who["name"])

    def item(label: str, end: str = "", popup: bool = False) -> str:
        attrs = ' aria-haspopup="menu" aria-expanded="true"' if popup and label == active else ' aria-haspopup="menu"' if popup else ""
        return f'<div class="menu-item{" is-active" if label == active else ""}" role="menuitem" tabindex="-1"{attrs}><span>{label}</span>{end}</div>'

    return (
        f'<div class="menu" role="menu" aria-label="Speaker {who["number"]}: {name}">'
        + item("Rename", hint("Enter"))
        + item("Show" if who["hidden"] else "Hide", hint("H"))
        + item("Show only", hint("Shift+H"))
        + '<div class="menu-separator" role="separator"></div>'
        + item("Merge into", ico("fold"), popup=True)
        + "</div>"
    )


def merge_menu(speakers: list[dict], lines: list[tuple], who: dict, active: int = 0) -> str:
    """The list of Merge into: each other speaker with a lane. A key from 1 to 7 selects one."""
    rows = "".join(
        f'<div class="menu-item{" is-active" if other["number"] == active else ""}" role="menuitem" tabindex="-1" '
        f'title="Give each line of {escape(who["name"])} to {escape(other["name"])}"><span class="spk-item">{spk_cell(other["number"])}'
        f'{data(escape(other["name"]))}</span>{hint(str(other["number"]))}</div>'
        for other in workspace_lanes(speakers, lines)
        if other["number"] != who["number"]
    )
    return f'<div class="menu" role="menu" aria-label="Merge into">{rows}</div>'


def name_menu(names: list[str], active: str = "") -> str:
    """The voices that fn8 remembers and whose name starts with the typed letters, while the user types a name."""
    rows = "".join(
        f'<div class="menu-item{" is-active" if name == active else ""}" role="menuitem" tabindex="-1" title="This speaker is {escape(name)}">'
        f'<span class="spk-item">{ico("voice")}{data(escape(name))}</span></div>'
        for name in names
    )
    return f'<div class="menu" role="menu" aria-label="Voices">{rows}</div>'


def pop_group(text: str, first: float, last: float, at: float, size: int = 3) -> tuple[list[str], int]:
    """The group of Word pop at the time `at`, and the current word in it. The words share the time.

    `size`: the words of a group: 3, or fewer if 3 words are wider than the picture (section 18.7).
    """
    words = text.split()
    index = min(len(words) - 1, int((at - first) / (last - first) * len(words)))
    start = index - index % size
    return words[start : start + size], index - start


def speaker_stage(
    speakers: list[dict],
    lines: list[tuple],
    at: float,
    height: int,
    style: str = "line",
    size: str = "M",
    font: str = "",
    selected: int = 0,
    top: float | None = None,
    highlight: str = SUB_YELLOW,
    group: int = 3,
) -> str:
    """The subtitles on the picture at the time `at`: 1 line, or 2 lines of 2 speakers, each in the color of its speaker.

    The lower slot is at the position of the style. The upper slot is SLOT_STEP text heights above it. If the
    upper slot has no room above, it is below the lower slot. `group`: the words of a group of Word pop.
    """
    slots = line_slots(speakers, lines)
    hidden = {who["number"] for who in speakers if who["hidden"]}
    base = SUB_DEFAULT_Y[style] if top is None else top
    step = SLOT_STEP * SUB_SIZES[style][size] * 100
    blocks = ""
    for index, (first, last, text, number) in enumerate(lines, 1):
        if not first <= at < last or number in hidden:
            continue
        slot = slots.get(index, "")
        words, now = pop_group(text, first, last, at, group) if style == "pop" else ([text], -1)
        place = base if slot != "upper" else base - step if base - 2 * step > 0 else base + step
        color = by_number(speakers, number)["color"]
        blocks += video_subs(
            words,
            style,
            size,
            now,
            height,
            top=round(place, 2),
            color=color,
            # A group of 1 word has no second word to differ from: it keeps the color of its speaker.
            highlight=color if len(words) == 1 else highlight,
            font=font,
            state="is-selected" if index == selected and style == "pop" else "",
            attrs=f'data-slot="{slot or "single"}" data-speaker="{number}" data-line="{index}" ',
        )
    return blocks


def split_job(percent: int, detail: str) -> str:
    """The second part of a subtitles job in the panel: fn8 finds who speaks each line."""
    return (
        '<div class="size-meter sub-job" data-state="running" role="status" aria-live="polite"><span class="label">Splitting voices</span>'
        f'<div class="size-meter-figure">{data(f"{percent}%")}</div>'
        f'<div class="progress" role="progressbar" aria-valuenow="{percent}" aria-valuemin="0" aria-valuemax="100" aria-label="Subtitles progress">'
        f'<div class="progress-fill" style="width: {percent}%"></div></div>'
        f'<div class="size-meter-format">{data(detail)}</div></div>'
    )


def limit_bar() -> str:
    """fn8 found more voices than a clip has speakers."""
    return infobar("warning", "Speaker limit", "9 voices", TIP_SPEAKER_LIMIT, role="status", tip_cls=_sub_tip)


def not_split_bar(model: bool = True) -> str:
    """The lines of a clip that fn8 did not split by voice. `model`: the voice model is on the disk."""
    if model:
        return infobar("info", "Not split", tip=TIP_NOT_SPLIT, actions=button("Split voices"), role="status", tip_cls=_sub_tip)
    return infobar("info", "Voice model", tip=TIP_VOICE_MODEL, actions=button("Download"), role="status", tip_cls=_sub_tip)


def speakers_panel(
    speakers: list[dict],
    lines: list[tuple],
    selected: int = 0,
    chosen: int = 0,
    style: str = "line",
    font: str = SUB_FONT,
    filter_by: int = 0,
    unsure: tuple[int, ...] = (),
    tag: str = "",
    bar: str = "",
    more: str = "",
    block_more: str = "",
    wheel: bool = False,
) -> str:
    """The tab Subtitles of a clip with speakers: the style, the speaker of the selection, the lines.

    `wheel`: the popover of the wheel of the color of the speaker is open.
    """
    current = chosen or (lines[selected - 1][3] if selected else 0)
    block = speaker_block(by_number(speakers, current), block_more, wheel) if current else ""
    return speaker_style(style, font=font) + block + bar + speaker_list(speakers, lines, selected, filter_by, unsure, tag, more)


def speakers_editor(
    title: str,
    clip: dict,
    speakers: list[dict],
    lines: list[tuple],
    at: float,
    selected: int = 0,
    chosen: int = 0,
    style: str = "line",
    font: str = SUB_FONT,
    unfolded: tuple[int, ...] = (),
    clip_unfolded: bool = False,
    tracks: list[tuple[str, int, bool]] | None = None,
    unsure: tuple[int, ...] = (),
    rename: tuple[int, str, str] | None = None,
    drag: tuple[int, int] | None = None,
    filter_by: int = 0,
    tag: str = "",
    bar: str = "",
    more: str = "",
    block_more: str = "",
    extra: str = "",
    timeline_extra: str = "",
    wheel: bool = False,
) -> str:
    """One editor screen in the workspace Subtitles. The picture shows the lines at the time `at`."""
    tracks = TRACKS if tracks is None else tracks
    picture = EDITOR_ROOM - workspace_height(speakers, lines, unfolded, clip_unfolded, tracks) - 2
    return editor(
        title,
        time=f"<b>{clock(at)}</b> / 0:30.0",
        line=speaker_timeline(30, clip["scene"].split()[0], speakers, lines, at, selected, chosen, unfolded, clip_unfolded, tracks, unsure, rename, drag, timeline_extra),
        panel=panel_tabs("Subtitles") + speakers_panel(speakers, lines, selected, chosen, style, font, filter_by, unsure, tag, bar, more, block_more, wheel),
        panel_label="Subtitles",
        tool_row=line_tools(speakers, lines, selected),
        stage=speaker_stage(speakers, lines, at, picture, style, font="" if font == SUB_FONT else font, selected=selected),
        extra=extra,
        queue=QUEUE_IDLE,
        copy=copy_button("save"),
        top=buffer_topbar("library", "auto"),
        mode="Subtitles",
        **clip,
    )


def editor_speakers() -> str:
    """The workspace with 7 speakers. Mira and the owner speak at the same time: 2 lines show, each in its color."""
    return speakers_editor("Editor, Subtitles workspace, 7 speakers", TEAM, TEAM_SPEAKERS, TEAM_LINES, TEAM_AT, TEAM_LINE, unsure=TEAM_UNSURE)


def editor_speakers_wheel() -> str:
    """The color wheel of a speaker: Mira has a color of the wheel, and the popover shows the wheel, the preview and the value.

    Only the cells of the wheel and the preview square show a hue; the frame, the words and Done are gray.
    """
    speakers = [{**who, "color": WHEEL_SAMPLE} if who["number"] == 2 else who for who in TEAM_SPEAKERS]
    return speakers_editor("Editor, Subtitles workspace, the color wheel", TEAM, speakers, TEAM_LINES, TEAM_AT, TEAM_LINE, unsure=TEAM_UNSURE, wheel=True)


def editor_speakers_2() -> str:
    """2 speakers: the owner, and the 1 voice that the split found in the Discord track."""
    return speakers_editor("Editor, Subtitles workspace, 2 speakers", FLICK, FLICK_SPEAKERS, FLICK_SPOKEN, FLICK_AT, FLICK_LINE)


def editor_speakers_1() -> str:
    """1 speaker: the clip has no Discord track, so each line is a line of the owner."""
    return speakers_editor("Editor, Subtitles workspace, 1 speaker", SOLO, SOLO_SPEAKERS, SOLO_LINES, 6.9, 2, tracks=SOLO_TRACKS)


def editor_speakers_rename() -> str:
    """The user types a name in the lane of speaker 4. fn8 remembers a voice with that start, and it shows the name."""
    names = f'<div class="mock-menu" style="top: 116px; left: 48px">{name_menu(["Lena"], "Lena")}</div>'
    return speakers_editor(
        "Editor, Subtitles workspace, a speaker name in edit",
        TEAM,
        TEAM_SPEAKERS,
        TEAM_LINES,
        5.6,
        chosen=4,
        unsure=TEAM_UNSURE,
        rename=(4, "Le", ""),
        timeline_extra=names,
    )


def editor_speakers_menu() -> str:
    """The More menu of a speaker, and the list of Merge into: the split found the voice of Mira 2 times."""
    who = by_number(TEAM_SPEAKERS, 7)
    open_more = icon_button("more", "More", attrs=OPENS_MENU + ' aria-expanded="true"')
    menus = (
        f'<div class="mock-menu" style="top: 305px; right: 16px">{speaker_menu(who, "Merge into")}</div>'
        f'<div class="mock-menu" style="top: 398px; right: 184px">{merge_menu(TEAM_SPEAKERS, TEAM_LINES, who, 2)}</div>'
    )
    return speakers_editor(
        "Editor, Subtitles workspace, speaker menu and Merge into",
        TEAM,
        TEAM_SPEAKERS,
        TEAM_LINES,
        12.7,
        chosen=7,
        unsure=TEAM_UNSURE,
        block_more=open_more,
        extra=menus,
    )


def editor_speakers_move() -> str:
    """The user drags line 20 from the lane of speaker 7 to the lane of Jonas. The key 3 does the same."""
    return speakers_editor(
        "Editor, Subtitles workspace, a line on its way to a different speaker",
        TEAM,
        TEAM_SPEAKERS,
        TEAM_LINES,
        24.3,
        20,
        unsure=TEAM_UNSURE,
        drag=(20, 3),
    )


def editor_speakers_hidden() -> str:
    """Show only on the owner: each other speaker is hidden, so the video has only the lines of the owner."""
    speakers = [{**who, "hidden": who["number"] != 1} for who in TEAM_SPEAKERS]
    return speakers_editor("Editor, Subtitles workspace, only the lines of the owner show", TEAM, speakers, TEAM_LINES, TEAM_AT, 8, unsure=TEAM_UNSURE)


def editor_speakers_pop() -> str:
    """2 lines at the same time in the style Word pop: 2 groups of words, each in the color of its speaker."""
    return speakers_editor(
        "Editor, Subtitles workspace, Word pop with 2 speakers at the same time",
        TEAM,
        TEAM_SPEAKERS,
        TEAM_LINES,
        TEAM_AT,
        TEAM_LINE,
        style="pop",
        font="Impact",
        unsure=TEAM_UNSURE,
    )


def editor_speakers_unfold() -> str:
    """The lane of Mira is unfolded: the voice shows below the bars, so the user sees where a line must end."""
    return speakers_editor(
        "Editor, Subtitles workspace, an unfolded lane", TEAM, TEAM_SPEAKERS, TEAM_LINES, TEAM_AT, TEAM_LINE, unfolded=(2,), unsure=TEAM_UNSURE
    )


def editor_speakers_clip() -> str:
    """The video and the sound lanes are unfolded in the workspace. The player keeps 184 px."""
    return speakers_editor(
        "Editor, Subtitles workspace, video and sound unfolded", TEAM, TEAM_SPEAKERS, TEAM_LINES, TEAM_AT, TEAM_LINE, clip_unfolded=True, unsure=TEAM_UNSURE
    )


def editor_speakers_filter() -> str:
    """The list shows the lines of Mira only, and the list of the filter is open."""
    choices = f'<div class="mock-menu" style="top: 417px; right: 50px">{filter_menu(TEAM_SPEAKERS, TEAM_LINES, 2, TEAM_UNSURE, 2)}</div>'
    return speakers_editor(
        "Editor, Subtitles workspace, the lines of one speaker", TEAM, TEAM_SPEAKERS, TEAM_LINES, TEAM_AT, TEAM_LINE, unsure=TEAM_UNSURE, filter_by=2, extra=choices
    )


def editor_speakers_limit() -> str:
    """fn8 found 9 voices. A clip has 7 speakers at most, so 2 voices went to the nearest speaker, and their lines are not sure."""
    return speakers_editor(
        "Editor, Subtitles workspace, more than 7 voices",
        TEAM,
        TEAM_SPEAKERS,
        TEAM_LINES,
        24.3,
        20,
        unsure=(4, 11, 15, 20),
        filter_by=-1,
        bar=limit_bar(),
    )


def editor_speakers_mix() -> str:
    """An old clip with one Mix track: the split runs on the mixed sound, and the owner is one of its speakers."""
    return speakers_editor(
        "Editor, Subtitles workspace, old clip with one Mix lane", WIDOW, WIDOW_SPEAKERS, WIDOW_SPOKEN, 11.3, 3, tracks=MIX_TRACKS, unsure=(2,), tag="Mix"
    )


def editor_speakers_not_split() -> str:
    """Subtitles that an older fn8 version made: each Discord line has the speaker 2, and Split voices starts the voice split."""
    return speakers_editor(
        "Editor, Subtitles workspace, voices not split", FLICK, FLICK_SPEAKERS, FLICK_SPOKEN, FLICK_AT, FLICK_LINE, bar=not_split_bar()
    )


def editor_speakers_keys() -> str:
    """The Keys list of the workspace: the keys 1 to 7 are the speakers."""
    return speakers_editor(
        "Editor, Subtitles workspace, keys", TEAM, TEAM_SPEAKERS, TEAM_LINES, TEAM_AT, TEAM_LINE, unsure=TEAM_UNSURE, extra=keys_list(SPEAKER_KEYS)
    )


def team_states(selected: int = 0) -> tuple[tuple[float, float, str, str], ...]:
    """The lines of the clip `Team wipe` for the one subtitle lane of the tab Export."""
    return tuple((first, last, text, "is-selected" if index == selected else "") for index, (first, last, text, _) in enumerate(TEAM_LINES, 1))


def team_editor(title: str, panel: str, tab: str, lines: bool = True, queue: str = "") -> str:
    """The clip `Team wipe` outside the workspace: the timeline of section 6 with one subtitle lane."""
    words = speaker_stage(TEAM_SPEAKERS, TEAM_LINES, TEAM_AT, 330) if lines else ""
    return editor(
        title,
        time=f"<b>{clock(TEAM_AT)}</b> / 0:30.0",
        line=timeline(
            30,
            "overwatch",
            0,
            30,
            TEAM_AT,
            subs=team_states() if lines else (),
            subs_slots=line_slots(TEAM_SPEAKERS, TEAM_LINES),
            levels=clip_levels(TEAM_SPEAKERS, TEAM_LINES, 30),
        ),
        panel=panel_tabs(tab) + panel,
        panel_label=tab,
        tool_row=tools(undo=lines),
        stage=words,
        queue=queue or QUEUE_IDLE,
        copy=copy_button("save" if lines else "original"),
        top=buffer_topbar("library", "auto"),
        **TEAM,
    )


def editor_speakers_export() -> str:
    """The tab Export of the same clip: the user left the workspace with U. The timeline of section 6 is back."""
    panel = version_targets(("18.6", "18.6", "18.6"), "20 MB") + size_meter("18.6", "20 MB", 93, "1600 x 900 · 60 fps · 30.0 s") + version_actions("save")
    return team_editor("Editor, 7 speakers, Export tab", panel, "Export")


def editor_speakers_running() -> str:
    """The second part of the subtitles job: fn8 has the words and finds the speaker of each Discord line."""
    panel = split_job(84, "24.1/30.0 s · Discord") + sub_actions(SUB_CANCEL)
    return team_editor("Editor, subtitles, voice split in progress", panel, "Subtitles", lines=False, queue=queue_button(running=1, percent=84))


# ---- Settings > Subtitles: the voice model and the voices that fn8 remembers.


def voice_model_row(state: str = "ready", percent: int = 0) -> str:
    """The row Voice model. `state`: "none", "downloading", "failed" (as "none": the info bar is below the row) or "ready"."""
    if state == "downloading":
        control = (
            f'<div class="progress model-progress" role="progressbar" aria-label="Download progress" aria-valuenow="{percent}" aria-valuemin="0" aria-valuemax="100">'
            f'<div class="progress-fill" style="width: {percent}%"></div></div>{data(f"13.0/{VOICE_MODEL_DOWNLOAD} MB")}{button("Cancel")}'
        )
    elif state == "ready":
        control = mark("ok") + data(f"{VOICE_MODEL_DISK} MB") + button("Remove")
    else:
        control = data(f"{VOICE_MODEL_DOWNLOAD} MB") + button("Download")
    return sub_setting("Voice model", TIP_VOICE_MODEL_READY if state == "ready" else TIP_VOICE_MODEL, control, f'data-voice-model="{state}"')


def voice_row(name: str, clips: int, day: str) -> str:
    """One voice that fn8 remembers: the name, the count of its clips, the day of the last clip, and Remove."""
    count = f"{clips} clip" + ("" if clips == 1 else "s")
    return (
        f'<li class="voice" aria-label="{escape(name)}, {count}">{ico("voice")}<span class="voice-name" data-content>{escape(name)}</span>'
        f'{data(f"{count} · {day}", "voice-data")}{icon_button("cross", f"Remove {escape(name)}", cls="icon-btn--quiet voice-remove")}</li>'
    )


def voices_block(voices: list[tuple[str, int, str]], more: str = "", on: bool = True) -> str:
    """The switch Remember voices, then the voices with their count. `more`: the More button with its open menu."""
    rows = "".join(voice_row(*voice) for voice in voices)
    listed = f'<ul class="voice-list" aria-label="Voices">{rows}</ul>' if voices else '<p class="voice-empty">No voices</p>'
    more_html = (more or icon_button("more", "More", attrs=OPENS_MENU)) if voices else ""
    return (
        sub_setting("Remember voices", TIP_REMEMBER, switch("Remember voices", on), "data-remember-voices")
        + f'<div class="voice-head" data-voices="{len(voices)}"><div class="setting-name"><span>Voices</span>{help_tip("Voices", TIP_VOICES)}'
        + f'{data(str(len(voices)), "game-count")}</div><div class="voice-head-end">{more_html}</div></div>'
        + listed
    )


def voices_view(title: str, rows: str, **more) -> str:
    more.setdefault("queue", QUEUE_IDLE)
    return settings("Subtitles", rows, title=title, fill=True, top=buffer_topbar("settings", "auto"), sections=PC_SECTIONS, **more)


def settings_subtitles_voices() -> str:
    """Settings > Subtitles with the voice model on the disk and 5 voices."""
    return voices_view("Settings, Subtitles, voices", subtitle_rows("ready", auto=True) + voice_model_row() + voices_block(VOICES))


def settings_subtitles_voices_empty() -> str:
    """The speech model is on the disk, the voice model is not, and fn8 remembers no voice."""
    return voices_view("Settings, Subtitles, no voice model and no voices", subtitle_rows("ready") + voice_model_row("none") + voices_block([]))


def components_speakers() -> str:
    """Each state of section 22 on one sheet."""
    global _sub_tip
    _sub_tip = ""
    try:
        return speakers_sheet()
    finally:
        _sub_tip = "help--end"


def speakers_sheet() -> str:
    """The content of the sheet. A tooltip opens to the right of its glyph."""

    def picture(label: str, content: str, crop: bool = False) -> str:
        return specimen(label, stage_specimen((crop_frame(0.5, "506 x 900") if crop else "") + content))

    def lanes(label: str, content: str) -> str:
        return row(specimen(label, content))

    def panel_part(label: str, content: str) -> str:
        return specimen(label, content, "specimen--panel")

    def setting_part(label: str, content: str, room: int = 0) -> str:
        return specimen(label, f'<div style="width: 520px; padding-bottom: {room}px">{content}</div>')

    def tool_part(label: str, content: str) -> str:
        return row(specimen(label, f'<div style="width: 928px">{content}</div>'))

    def on(at: float = TEAM_AT, speakers: list[dict] | None = None, **more) -> str:
        """The lines of the clip `Team wipe` on the small picture of a specimen: it is 178 px high."""
        return speaker_stage(TEAM_SPEAKERS if speakers is None else speakers, TEAM_LINES, at, 178, **more)

    def one(who: dict) -> str:
        """One line in the color of one speaker."""
        return video_subs(["pull them in, pull them in"], height=178, color=who["color"], attrs=f'data-slot="single" data-speaker="{who["number"]}" ')

    def stage(speakers: list[dict] | None = None, **more) -> str:
        return speaker_timeline(30, "overwatch", TEAM_SPEAKERS if speakers is None else speakers, TEAM_LINES, TEAM_AT, unsure=TEAM_UNSURE, **more)

    only_owner = [{**who, "hidden": who["number"] != 1} for who in TEAM_SPEAKERS]
    two_hidden = [{**who, "hidden": who["number"] in (4, 6)} for who in TEAM_SPEAKERS]
    mira, four, owner = (by_number(TEAM_SPEAKERS, number) for number in (2, 4, 1))
    summary = f'<div class="timeline timeline--subs" style="--seconds: 30">{sub_lane(team_states(TEAM_LINE), "", 30, line_slots(TEAM_SPEAKERS, TEAM_LINES))}</div>'
    names = "".join(
        f'<tr><td>{spk_cell(number)}</td><td data-doc>{label}</td><td><div class="inline-control"><div class="sub-colors" role="radiogroup" aria-label="Color of speaker {number}">'
        f'<button class="sub-swatch" type="button" role="radio" aria-checked="true" aria-label="{label}" title="{label} · {color}"><i style="background: {color}"></i></button></div>'
        f'{data(color)}</div></td></tr>'
        for number, (label, color) in enumerate(SPEAKER_COLORS, 1)
    )
    color_head = "".join(doc("th", text) for text in ("Speaker", "Color at the start", "Value"))
    body = (
        doc("h1", "fn8 v2 components: speakers")
        + doc(
            "p",
            "The subtitles know who speaks. The Mic track is the owner, and fn8 splits the Discord track by voice into 6 speakers at most. "
            "In the UI, a speaker is its number, its name and its lane. The color of a speaker is content of the video: it shows on the picture and in a swatch. "
            'Add "#light" to the address for the light theme.',
            "sheet-lead",
        )
        + doc("h2", "The 7 colors: each speaker starts with the color of its number")
        + f'<table class="sheet-table" style="max-width: 560px"><thead><tr>{color_head}</tr></thead><tbody>{names}</tbody></table>'
        + doc("h2", "On the picture: one line in each of the 7 colors")
        + row(*(picture(f"{number}: {label}", one(speaker(number))) for number, (label, _) in enumerate(SPEAKER_COLORS, 1)))
        + doc("h2", "On the picture: 2 speakers at the same time")
        + row(
            picture("Line, M: Mira started first and has the lower slot, the owner has the upper slot", on()),
            picture("Line, L", on(size="L")),
            picture("Word pop, M: 2 groups of words, each with 1 current word", on(style="pop")),
            picture("Word pop with the crop 9:16: 1 word fits", on(style="pop", size="S", group=1), crop=True),
        )
        + row(
            picture("0.5 s later, the line of Mira is over: the line of the owner stays in the upper slot", on(10.3)),
            picture("The block is at the top of the picture: the second line is below the first line", on(top=10)),
            picture("Mira is hidden: the line of the owner shows alone, in the lower slot", on(speakers=[{**who, "hidden": who["number"] == 2} for who in TEAM_SPEAKERS])),
            picture("No name is before a line: the color gives the speaker", on(17.3)),
        )
        + doc("h2", "Timeline of the workspace: one lane for each speaker, and the video and the sound lanes as 1 thin row")
        + lanes("7 speakers, each lane folded: 232 px. Line 7 is selected, and lines 11 and 20 are not sure (a dashed bar).", stage(selected=TEAM_LINE))
        + lanes("The lane of Mira is unfolded: the voice below the bars, the count of the lines and the track", stage(selected=TEAM_LINE, unfolded=(2,)))
        + lanes("Speakers 4 and 6 are hidden: an inverse toggle, a gray name, dashed bars with no fill", stage(speakers=two_hidden))
        + lanes("Show only on the owner", stage(speakers=only_owner))
        + lanes("A drag of line 20 from speaker 7 to Jonas: the lane below the pointer has a frame", stage(selected=20, drag=(20, 3)))
        + lanes("The user types a name in the lane of speaker 4", stage(chosen=4, rename=(4, "Le", "")))
        + lanes("The video and the sound lanes are unfolded", stage(selected=TEAM_LINE, clip_unfolded=True))
        + lanes("2 speakers", speaker_timeline(30, "valorant", FLICK_SPEAKERS, FLICK_SPOKEN, FLICK_AT, FLICK_LINE))
        + lanes("1 speaker: a clip with a Game track and a Mic track", speaker_timeline(30, "valorant", SOLO_SPEAKERS, SOLO_LINES, 6.9, 2, tracks=SOLO_TRACKS))
        + doc("h2", "Timeline of the tab Export: one subtitle lane. 2 lines at the same time have a bar of half the height.")
        + lanes("The upper bar is the upper line on the picture", summary)
        + doc("h2", "The tools row of the workspace: the actions of the selected line")
        + tool_part("Line 7 of Mira is selected. The cells move the line: the keys 1 to 7.", line_tools(TEAM_SPEAKERS, TEAM_LINES, TEAM_LINE))
        + tool_part("The caret is between 2 words: Split is on", line_tools(TEAM_SPEAKERS, TEAM_LINES, TEAM_LINE, split=True))
        + tool_part("No line is selected", line_tools(TEAM_SPEAKERS, TEAM_LINES))
        + tool_part("2 speakers: New makes speaker 3", line_tools(FLICK_SPEAKERS, FLICK_SPOKEN, FLICK_LINE))
        + doc("h2", "The speaker of the selection, in the right panel")
        + row(
            panel_part("fn8 recognized the voice: the mark, Recognized, and Not Mira", speaker_block(mira)),
            panel_part("A speaker with no name", speaker_block(four)),
            panel_part("The owner: the voice of the Mic track", speaker_block(owner)),
        )
        + row(
            panel_part("A color from the hex field: no swatch is checked", speaker_block({**four, "color": "#B0FF00"})),
            specimen("More menu of a speaker", speaker_menu(four)),
            specimen("Merge into: the other speakers", merge_menu(TEAM_SPEAKERS, TEAM_LINES, four, 2)),
            specimen("The voices that start with the typed letters", name_menu(["Lena"], "Lena")),
        )
        + doc("h2", "The lines: each row has the cell of its speaker")
        + row(
            panel_part("All lines. A dashed cell: fn8 is not sure.", speaker_list(TEAM_SPEAKERS, TEAM_LINES, TEAM_LINE, unsure=TEAM_UNSURE)),
            panel_part("The lines of Mira", speaker_list(TEAM_SPEAKERS, TEAM_LINES, TEAM_LINE, 2, TEAM_UNSURE)),
            panel_part("The lines that are not sure", speaker_list(TEAM_SPEAKERS, TEAM_LINES, 11, -1, TEAM_UNSURE)),
        )
        + row(
            panel_part("Speakers 4 and 6 are hidden: a line through the words", speaker_list(two_hidden, TEAM_LINES, TEAM_LINE, unsure=TEAM_UNSURE)),
            panel_part("An old clip: the tag Mix", speaker_list(WIDOW_SPEAKERS, WIDOW_SPOKEN, 3, tag="Mix")),
            specimen("The list of the filter", filter_menu(TEAM_SPEAKERS, TEAM_LINES, 0, TEAM_UNSURE, 2)),
            specimen("More menu of the lines", menu(SPEAKER_LINES_MENU, aria="Subtitles")),
        )
        + doc("h2", "The job and the info bars of the panel")
        + row(
            panel_part("The second part of a subtitles job", split_job(84, "24.1/30.0 s · Discord") + sub_actions(SUB_CANCEL)),
            panel_part("The second part on an old clip", split_job(84, "24.1/30.0 s · Mix") + sub_actions(SUB_CANCEL)),
        )
        + row(
            panel_part("More than 7 voices", limit_bar()),
            panel_part("Subtitles of an older fn8 version", not_split_bar()),
            panel_part("The same, and the voice model is not on the disk", not_split_bar(model=False)),
        )
        + doc("h2", "Settings > Subtitles")
        + row(
            setting_part("The voice model is not on the disk", voice_model_row("none")),
            setting_part("The download runs", voice_model_row("downloading", 35)),
            setting_part("The download failed: the info bar of section 18", voice_model_row("failed") + sub_bar("download", "")),
        )
        + row(
            setting_part("The voice model is on the disk", voice_model_row()),
            setting_part("Remember voices is off: fn8 keeps the voices that it has, and it uses none", voices_block(VOICES[:2], on=False)),
        )
        + row(
            setting_part("5 voices", voices_block(VOICES)),
            setting_part("No voice", voices_block([])),
            specimen("More menu of Voices", menu([("Remove all", "", "")], aria="Voices")),
        )
        + doc("h2", "Snackbars and keys")
        + row(
            specimen("Merge into, Undo for 8 s", snackbar("check", "Merged", actions=data("Speaker 7 · Mira") + button("Undo", "Ctrl+Z"))),
            specimen("Remove of a voice, Undo for 8 s", snackbar("", "Voice removed", actions=data("Lena") + button("Undo", "Ctrl+Z"))),
            specimen("Remove all, Undo for 8 s", snackbar("", "Voices removed", actions=data("5") + button("Undo", "Ctrl+Z"))),
        )
        + row(specimen("Keys: the workspace", keys_list(SPEAKER_KEYS)))
    )
    return page("Components: speakers", body, sheet=True)


PAGES.update(
    {
        "editor-speakers": ("Editor: Subtitles workspace, 7 speakers", "One lane for each speaker, 2 lines at the same time on the picture", editor_speakers),
        "editor-speakers-2": ("Editor: Subtitles workspace, 2 speakers", "The owner and 1 Discord voice", editor_speakers_2),
        "editor-speakers-1": ("Editor: Subtitles workspace, 1 speaker", "A clip with no Discord track", editor_speakers_1),
        "editor-speakers-rename": ("Editor: speakers, a name in edit", "The user types in the lane, and fn8 shows a voice that it remembers", editor_speakers_rename),
        "editor-speakers-menu": ("Editor: speakers, More menu and Merge into", "2 speakers become 1", editor_speakers_menu),
        "editor-speakers-move": ("Editor: speakers, a line to a different speaker", "A drag of a bar to a different lane, or a key from 1 to 7", editor_speakers_move),
        "editor-speakers-hidden": ("Editor: speakers, Show only", "Only the lines of the owner show on the video", editor_speakers_hidden),
        "editor-speakers-pop": ("Editor: speakers, Word pop", "2 groups of words at the same time", editor_speakers_pop),
        "editor-speakers-unfold": ("Editor: speakers, an unfolded lane", "The voice shows below the bars", editor_speakers_unfold),
        "editor-speakers-clip": ("Editor: speakers, video and sound unfolded", "The lanes of section 6 below the speaker lanes", editor_speakers_clip),
        "editor-speakers-filter": ("Editor: speakers, the lines of one speaker", "The filter of the list and its open list", editor_speakers_filter),
        "editor-speakers-limit": ("Editor: speakers, more than 7 voices", "The info bar Speaker limit and the lines that are not sure", editor_speakers_limit),
        "editor-speakers-mix": ("Editor: speakers, old clip", "The split runs on the one Mix track", editor_speakers_mix),
        "editor-speakers-not-split": ("Editor: speakers, voices not split", "Subtitles of an older version, and Split voices", editor_speakers_not_split),
        "editor-speakers-keys": ("Editor: speakers, keys", "The Keys list of the workspace", editor_speakers_keys),
        "editor-speakers-export": ("Editor: 7 speakers, Export tab", "Outside the workspace: one subtitle lane", editor_speakers_export),
        "editor-speakers-running": ("Editor: speakers, voice split in progress", "The second part of the subtitles job", editor_speakers_running),
        "editor-speakers-wheel": ("Editor: speakers, the color wheel", "Any color for a speaker: the wheel in a popover", editor_speakers_wheel),
        "settings-subtitles-voices": ("Settings: Subtitles, voices", "The voice model, Remember voices, and 5 voices", settings_subtitles_voices),
        "settings-subtitles-voices-empty": ("Settings: Subtitles, no voices", "No voice model, no voice", settings_subtitles_voices_empty),
        "components-speakers": ("Components: speakers", "Each state of the lanes, the picture, the tools row, the panel and the settings", components_speakers),
    }
)


# ---------------------------------------------------------------- mic level (spec section 25, WP-D18)

# The bar: MIC_CELLS cells of MIC_STEP_DB dB, from MIC_FLOOR_DB at the left to 0 dB at the right.
# Cell k (1 to 30) covers the levels above -60 + 2 (k - 1) dB, up to -60 + 2 k dB.
MIC_CELLS = 30
MIC_STEP_DB = 2
MIC_FLOOR_DB = -60
# The last 3 cells (above -6 dB) are hatched while they are not lit: near the limit.
MIC_HOT = 3
# The bar rises at once and falls at most this many dB in 1 update (10 updates each second: 40 dB/s).
MIC_FALL_DB = 4
# The peak mark holds the highest level for this many updates (2 s), then it goes to the bar.
MIC_HOLD = 20

TIP_MICROPHONE = "Adds the microphone, which fn8 opens only while the buffer is on."
TIP_MICROPHONE_APP = "Adds the microphone, which fn8 opens while the buffer is on or while this page is open."
TIP_MIC_DEVICE = "The microphone that fn8 adds to each clip."
TIP_MIC_LEVEL = "The sound that the buffer gets from this microphone, so each clip has this level."
TIP_MIC_LEVEL_APP = "The sound of this microphone, also with the buffer off, while this page is open."
TIP_MIC_LOUD = "The voice is near the limit and can distort, so lower the gain of the microphone."

# state: (the kind of the mark, the word, the tooltip). "live": the bar moves, and the row has no state word.
MIC_STATES = {
    "live": ("", "", TIP_MIC_LEVEL),
    "muted": ("warning", "Muted", "The microphone sends only silence for 10 s, so check its mute button and the microphone access of Windows."),
    "reconnecting": ("wait", "Reconnecting", "The microphone stopped, so fn8 opens it again, and clips have no voice until then."),
    "failed": ("fail", "Cannot open", "fn8 cannot open a microphone and tries again every 2 s, so check the cable and Mic device."),
    "buffer-off": ("", "Buffer off", "fn8 reads the microphone only while the buffer records, so the bar moves while a game runs."),
    "off": ("", "Off", "Microphone is off, so clips have no voice."),
    "not-running": ("", "Not running", "The recorder is not running, so fn8 cannot read the microphone."),
}

MIC_DEVICE = "Default · Headset Mic"


def mic_cells_lit(db: int) -> int:
    """The count of the lit cells for a level in dB (an integer from -60 to 0)."""
    if db <= MIC_FLOOR_DB:
        return 0
    return min(MIC_CELLS, math.ceil((db - MIC_FLOOR_DB) / MIC_STEP_DB))


def mic_ballistics(peaks: list[int]) -> list[tuple[int, int]]:
    """The bar and the peak mark after each update. `peaks`: the peak of each 100 ms window in dB, as the recorder sends it.

    The bar rises at once and falls at most MIC_FALL_DB in 1 update. The peak mark takes each higher level at once,
    holds it for MIC_HOLD updates, then goes to the bar.
    """
    shown = peak = MIC_FLOOR_DB
    age = 0
    frames = []
    for value in peaks:
        shown = max(value, shown - MIC_FALL_DB, MIC_FLOOR_DB)
        if value >= peak:
            peak, age = value, 0
        else:
            age += 1
            if age >= MIC_HOLD:
                peak, age = shown, 0
        frames.append((shown, max(peak, shown)))
    return frames


def mic_meter(level: int | None, peak: int | None, spoken: str) -> str:
    """The bar. `level`: the bar in dB, None while no sound comes. `peak`: the peak mark in dB. `spoken`: aria-valuetext."""
    lit = mic_cells_lit(level) if level is not None else 0
    top = mic_cells_lit(peak) if peak is not None else 0
    cells = []
    for index in range(1, MIC_CELLS + 1):
        classes = "mic-cell" + (" mic-cell--hot" if index > MIC_CELLS - MIC_HOT else "")
        classes += " is-lit" if index <= lit else " is-peak" if index == top else ""
        cells.append(f'<i class="{classes}"></i>')
    if level is None:
        values = f'aria-valuenow="{MIC_FLOOR_DB}" aria-valuetext="{spoken}"'
        return (
            f'<div class="mic-meter mic-meter--idle" role="meter" aria-label="Mic level" aria-valuemin="{MIC_FLOOR_DB}" aria-valuemax="0" {values}>'
            f'<span class="mic-cells" aria-hidden="true">{"".join(cells)}</span></div>'
        )
    return (
        f'<div class="mic-meter" role="meter" aria-label="Mic level" aria-valuemin="{MIC_FLOOR_DB}" aria-valuemax="0" '
        f'aria-valuenow="{peak}" aria-valuetext="{spoken}" data-level="{level}"><span class="mic-cells" aria-hidden="true">{"".join(cells)}</span></div>'
    )


def mic_control(state: str = "live", level: int = MIC_FLOOR_DB, peak: int | None = None) -> str:
    """The control of the row Mic level: Loud and the readout, or the state word, then the bar.

    The bar is at the right edge, as each other control of Settings. `level` and `peak` count only in the state "live".
    The readout is the peak mark in dB. The part at the left of the bar has a fixed width, so that a word never moves the bar.
    """
    kind, word, _ = MIC_STATES[state]
    if state != "live":
        status = f'<span class="mic-state" role="status">{mark(kind) if kind else ""}<span>{word}</span></span>'
        return f'<div class="mic-text">{status}</div>' + mic_meter(None, None, word)
    top = max(level, peak if peak is not None else level)
    loud = mic_cells_lit(top) == MIC_CELLS
    spoken = f"{top} dB" + (", loud" if loud else "")
    end = (
        '<span class="mic-state" role="status"></span>'
        + ('<span class="mic-loud" aria-hidden="true">Loud</span>' if loud else "")
        + f'<span class="mic-readout" aria-hidden="true" data-content>{top} dB</span>'
    )
    return f'<div class="mic-text">{end}</div>' + mic_meter(level, top, spoken)


def mic_row(state: str = "live", level: int = MIC_FLOOR_DB, peak: int | None = None, tip_open: bool = False, tip: str = "", source: str = "") -> str:
    """The row Mic level, right below Mic device. `tip`: a tooltip other than that of the state. `source`: "app" for way 2."""
    text = tip or MIC_STATES[state][2]
    if state == "live" and not tip and mic_cells_lit(max(level, peak if peak is not None else level)) == MIC_CELLS:
        text = TIP_MIC_LOUD
    attrs = f'data-mic="{state}"' + (f' data-mic-source="{source}"' if source else "")
    return sub_setting("Mic level", text, mic_control(state, level, peak), attrs, tip_open=tip_open)


def mic_device(value: str = MIC_DEVICE, disabled: bool = False) -> str:
    """The select of Mic device. It is disabled while Microphone is off, as in the build."""
    return (
        f'<button class="select" type="button" aria-haspopup="listbox" aria-label="Mic device"{" disabled" if disabled else ""}>'
        f"{data(value)}{ico('down')}</button>"
    )


def audio_rows(mic: str, microphone: bool = True, device: str = MIC_DEVICE, microphone_tip: str = TIP_MICROPHONE, microphone_open: bool = False) -> str:
    """Settings > Audio as it is built (WP-U13), with the row Mic level below Mic device. `mic`: the row Mic level."""
    return (
        setting("Source", "Game keeps music players and browsers out of the clip.", segmented(["Game", "System", "Off"], "Game", "Source"))
        + setting("Discord voice", "Adds the voice chat of Discord to each clip.", switch("Discord voice", True))
        + setting("Microphone", microphone_tip, switch("Microphone", microphone), tip_open=microphone_open)
        + setting("Mic device", TIP_MIC_DEVICE, mic_device(device, disabled=not microphone))
        + mic
        + setting("Loudness", "fn8 sets each saved clip to a common loudness.", switch("Loudness", False))
        + setting("Balance", "fn8 makes the game, the voices and the music about equally loud in each saved clip.", switch("Balance", False))
    )


def mic_view(title: str, mic: str, view: str = "game", **rows) -> str:
    """Settings > Audio. `view`: the top bar of section 17 ("game": a game records, "auto": fn8 waits for a game)."""
    return settings("Audio", audio_rows(mic, **rows), title=title, top=buffer_topbar("settings", view), sections=PC_SECTIONS, queue=QUEUE_IDLE)


def settings_audio_mic() -> str:
    """A game records and the owner speaks: the bar, the peak mark and the readout. The tooltip is open."""
    return mic_view("Settings, Audio, Mic level, speech", mic_row("live", -14, -9, tip_open=True))


def settings_audio_mic_silence() -> str:
    """A game records and the owner says nothing: the noise of the room lights 2 cells."""
    return mic_view("Settings, Audio, Mic level, silence", mic_row("live", -57))


def settings_audio_mic_loud() -> str:
    """A loud peak: the top cell is lit, and Loud shows while the peak mark is in it."""
    return mic_view("Settings, Audio, Mic level, loud", mic_row("live", -3, -1, tip_open=True))


def settings_audio_mic_muted() -> str:
    """The microphone sends only silence for 10 s."""
    return mic_view("Settings, Audio, Mic level, muted", mic_row("muted", tip_open=True))


def settings_audio_mic_reconnecting() -> str:
    """The stream stopped (a read error, or 2 s with no packet), and the recorder opens it again."""
    return mic_view("Settings, Audio, Mic level, reconnecting", mic_row("reconnecting", tip_open=True))


def settings_audio_mic_cannot_open() -> str:
    """No microphone is connected, or it does not open: the recorder tries again every 2 s."""
    return mic_view("Settings, Audio, Mic level, cannot open", mic_row("failed", tip_open=True), device="Default")


def settings_audio_mic_buffer_off() -> str:
    """Way 1: fn8 waits for a game, so the recorder reads no microphone, and the bar stays still."""
    return mic_view("Settings, Audio, Mic level, buffer off", mic_row("buffer-off", tip_open=True), view="auto")


def settings_audio_mic_off() -> str:
    """Microphone is off: Mic device is disabled, and the bar is still."""
    return mic_view("Settings, Audio, Mic level, microphone off", mic_row("off"), microphone=False)


def settings_audio_mic_app() -> str:
    """Way 2: the app reads the microphone while this page is open, also with the buffer off. The tooltip of Microphone changes."""
    return mic_view(
        "Settings, Audio, Mic level, the app reads the microphone",
        mic_row("live", -18, -12, tip=TIP_MIC_LEVEL_APP, source="app"),
        view="auto",
        microphone_tip=TIP_MICROPHONE_APP,
        microphone_open=True,
    )


# 1 word, then silence: the peak of each 100 ms window in dB (synthetic data).
MIC_WORD = [-57, -20, -9, -12, -15] + [-57] * 25
# The frames of the sheet: (update, what the frame shows).
MIC_WORD_FRAMES = [
    (0, "0.0 s: silence, the noise of the room"),
    (1, "0.1 s: the word starts, the bar rises at once"),
    (2, "0.2 s: the loudest part of the word"),
    (3, "0.3 s: the bar falls 4 dB, the peak mark stays"),
    (5, "0.5 s: silence again, the bar falls 4 dB each update"),
    (8, "0.8 s"),
    (12, "1.2 s: the bar is almost down"),
    (22, "2.2 s: after 2 s, the peak mark goes to the bar"),
]


def components_mic() -> str:
    """Each state of section 25 on one sheet."""

    def rows(label: str, content: str, room: int = 0) -> str:
        return specimen(label, f'<div style="width: 640px; padding-bottom: {room}px">{content}</div>')

    def state(label: str, name: str) -> str:
        return row(rows(label, mic_row(name, tip_open=True), 56))

    def frame(label: str, level: int, peak: int) -> str:
        return specimen(label, f'<div class="setting-control" style="justify-content: flex-start">{mic_control("live", level, peak)}</div>')

    frames = mic_ballistics(MIC_WORD)
    lines = "".join(
        doc("span", label) + f'<div class="setting-control" style="justify-content: flex-start">{mic_control("live", *frames[update])}</div>'
        for update, label in MIC_WORD_FRAMES
    )
    strip = specimen(
        "The same bar at 8 moments: the left edge stays, so the eye sees the rise and the fall",
        f'<div style="display: grid; grid-template-columns: 440px auto; gap: 6px 16px; align-items: center">{lines}</div>',
    )
    head = "".join(doc("th", text) for text in ("State", "When (data of section 25.10)", "Bar", "Word and mark"))
    table_rows = [
        ("Live", "Status.mic = open, the buffer records", "Moves", "None. Loud while the peak mark is in the top cell."),
        ("Muted", "Status.mic = muted: only silent packets, or only zeros, for 10 s", "Still, dashed", "Muted, the exclamation mark"),
        ("Reconnecting", "Status.mic = reopening: a read error, or 2 s with no packet", "Still, dashed", "Reconnecting, the waiting mark"),
        ("Cannot open", "Status.mic = failed: the open failed, a retry every 2 s", "Still, dashed", "Cannot open, the inverse cross"),
        ("Buffer off", "Way 1: the buffer does not record (Off, or Auto with no game)", "Still, dashed", "Buffer off"),
        ("Off", "audio.microphone = false", "Still, dashed", "Off"),
        ("Not running", "The app has no connection to the recorder", "Still, dashed", "Not running"),
    ]
    table = "".join("<tr>" + "".join(doc("td", cell) for cell in cells) + "</tr>" for cells in table_rows)
    body = (
        doc("h1", "fn8 v2 components: mic level")
        + doc(
            "p",
            "Settings > Audio gets the row Mic level, right below Mic device. The bar shows the sound that the buffer gets from the microphone, "
            "10 times each second, so the owner sees that each clip gets the voice. The bar is not a control. "
            'Add "#light" to the address for the light theme.',
            "sheet-lead",
        )
        + doc("h2", "The bar: 30 cells of 2 dB, from -60 dB at the left to 0 dB at the right. The 3 hatched cells are above -6 dB: near the limit.")
        + row(rows("Silence: the noise of a room lights 2 cells", mic_row("live", -57)))
        + row(rows("Speech: the bar, the peak mark of the last 2 s, and the peak as a number", mic_row("live", -14, -9)))
        + row(rows("A loud peak: the top cell is lit, and the inverse cell Loud shows while the peak mark is in it", mic_row("live", -3, -1)))
        + row(rows("Only zeros: no cell is lit, and the number reads -60 dB. After 10 s the state is Muted.", mic_row("live", -60)))
        + doc("h2", "Each state with no sound, with its tooltip: the frame of the bar is dashed")
        + state("Muted", "muted")
        + state("Reconnecting", "reconnecting")
        + state("Cannot open", "failed")
        + state("Buffer off (way 1)", "buffer-off")
        + state("Microphone is off", "off")
        + state("The recorder does not run", "not-running")
        + doc("h2", "Motion: 1 word, then silence. 1 update each 100 ms. No CSS transition: each update sets the cells.")
        + row(strip)
        + doc("h2", "A change of Mic device: the recorder opens the new microphone")
        + row(
            frame("The old microphone", -22, -16),
            specimen("Up to the first sound of the new one", f'<div class="setting-control" style="justify-content: flex-start">{mic_control("reconnecting")}</div>'),
            frame("The new microphone", -26, -26),
        )
        + doc("h2", "Way 2 (question 1, B): the app reads the microphone while this page is open, also with the buffer off")
        + row(rows("The tooltip says it", mic_row("live", -18, -12, tip=TIP_MIC_LEVEL_APP, source="app", tip_open=True), 56))
        + doc("h2", "The states")
        + f'<table class="sheet-table"><thead><tr>{head}</tr></thead><tbody>{table}</tbody></table>'
    )
    return page("Components: mic level", body, sheet=True)


PAGES.update(
    {
        "settings-audio-mic": ("Settings: Audio, Mic level, speech", "The bar moves when you speak", settings_audio_mic),
        "settings-audio-mic-silence": ("Settings: Audio, Mic level, silence", "The noise of the room", settings_audio_mic_silence),
        "settings-audio-mic-loud": ("Settings: Audio, Mic level, loud", "A peak near the limit: Loud", settings_audio_mic_loud),
        "settings-audio-mic-muted": ("Settings: Audio, Mic level, muted", "Only silence for 10 s", settings_audio_mic_muted),
        "settings-audio-mic-reconnecting": ("Settings: Audio, Mic level, reconnecting", "The stream stopped, fn8 opens it again", settings_audio_mic_reconnecting),
        "settings-audio-mic-cannot-open": ("Settings: Audio, Mic level, cannot open", "No microphone opens, a retry every 2 s", settings_audio_mic_cannot_open),
        "settings-audio-mic-buffer-off": ("Settings: Audio, Mic level, buffer off", "Way 1: the bar moves only while the buffer records", settings_audio_mic_buffer_off),
        "settings-audio-mic-off": ("Settings: Audio, Mic level, microphone off", "Microphone is off", settings_audio_mic_off),
        "settings-audio-mic-app": ("Settings: Audio, Mic level, way 2", "The app reads the microphone while this page is open", settings_audio_mic_app),
        "components-mic": ("Components: mic level", "The bar, each state, the motion, a device change and way 2", components_mic),
    }
)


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
