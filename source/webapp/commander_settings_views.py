"""The /settings/commander page: the favorites of the Commander, and the
languages its inspector colors.

A favorite is a directory with a name. The Commander's Action wizard lists
them under Favorites, in the order they have here, and goes to the one that
is chosen; the first ten have a digit as their key. The page adds, renames,
re-points, reorders and removes them, and imports those of the desktop's file
manager (system_favorites.py), where there is a reader for it.

Each language has a checkbox, which is stored as soon as it is clicked.

The markup and styles are here, the page's logic in
static/commander-settings.js, and the JSON it talks to in
commander_favorites_api.py and commander_languages_api.py. Dialogs follow notes/ui-modals.md, the rename
notes/ui-modal-rename.md, and the menu of a row notes/ui-kebab-menu.md.
"""
from pathlib import Path

from flask import render_template_string

import system_favorites

from .core import app

_PAGE_JS = Path(__file__).resolve().parent.parent / "static" / "commander-settings.js"


def _page_js_version() -> int:
    """mtime of the page's script, so a changed script is fetched again."""
    try:
        return int(_PAGE_JS.stat().st_mtime)
    except OSError:
        return 0


COMMANDER_SETTINGS_TEMPLATE = """
<!doctype html>
<title>Commander &mdash; rainbox</title>
<link rel="stylesheet" href="/static/ui-modal.css">
<style>
  body{font-family:system-ui,sans-serif;margin:0;color:var(--text)}
  .cs-main{max-width:860px;margin:1.5rem auto;padding:0 1.5rem}
  .cs-main h1{margin:0 0 1rem}
  .cs-main h2{margin:1.6rem 0 0.4rem;font-size:1.1rem}
  .cs-about{margin:0 0 0.9rem;color:var(--body);line-height:1.45}
  .cs-about kbd,.cs-key{font-family:ui-monospace,SFMono-Regular,Menlo,monospace;font-size:0.85rem;
    border:1px solid var(--border);border-bottom-width:2px;border-radius:5px;background:var(--panel);color:var(--body);padding:0 0.35em}
  .cs-actions{display:flex;gap:8px;flex-wrap:wrap;margin:0 0 0.9rem}
  .cs-btn{border:1px solid var(--border);background:var(--surface);color:var(--body);border-radius:6px;padding:0.4em 0.8em;
    font:inherit;font-size:0.92rem;cursor:pointer}
  .cs-btn:hover{border-color:var(--accent);color:var(--accent)}
  .cs-list{list-style:none;margin:0;padding:0;border:1px solid var(--line);border-radius:12px;overflow:hidden}
  .cs-list:empty{display:none}
  /* A row: the grip it is dragged by, the key it has in the wizard, its name
     over its path, and its menu. The path is shown whole, on as many lines
     as it needs. */
  .cs-row{display:grid;grid-template-columns:18px 26px minmax(0,1fr) 28px;gap:10px;
    align-items:center;padding:6px 12px;border-top:1px solid var(--line);background:var(--surface)}
  .cs-what{display:flex;flex-direction:column;align-items:flex-start;min-width:0}
  .cs-row:first-child{border-top:none}
  .cs-row:hover{background:var(--panel)}
  .cs-grip{color:var(--faint);cursor:grab;-webkit-user-select:none;user-select:none;text-align:center}
  .cs-key{justify-self:center;min-width:1.1em;text-align:center}
  .cs-key:empty{visibility:hidden}
  /* The name is the control that renames (notes/ui-modal-rename.md). */
  .cs-name{font:inherit;font-weight:600;color:var(--text);background:none;text-align:left;border:1px solid transparent;
    border-radius:6px;padding:2px 8px;margin-left:-8px;cursor:pointer;max-width:100%;overflow:hidden;
    text-overflow:ellipsis;white-space:nowrap}
  .cs-name:hover{border-color:var(--border);background:var(--surface)}
  .cs-path{font-family:ui-monospace,SFMono-Regular,Menlo,monospace;font-size:0.88rem;color:var(--body);
    overflow-wrap:anywhere;padding-bottom:2px}
  .cs-row.cs-dragged{opacity:0.45}
  /* Where a dragged row would land: a line over or under the row it is on. */
  .cs-row.cs-drop-before{box-shadow:inset 0 2px 0 var(--accent)}
  .cs-row.cs-drop-after{box-shadow:inset 0 -2px 0 var(--accent)}
  .cs-kebab{border:none;background:none;cursor:pointer;color:var(--muted);width:1.6rem;height:1.6rem;padding:0;border-radius:5px;
    display:inline-flex;align-items:center;justify-content:center}
  .cs-kebab::before{content:"";width:3px;height:3px;border-radius:50%;background:currentColor;
    box-shadow:-5px 0 0 currentColor,5px 0 0 currentColor}
  .cs-kebab:hover{background:var(--selected-hover);color:var(--text)}
  .cs-menu{position:fixed;z-index:1000;min-width:160px;background:var(--surface);border:1px solid var(--border);border-radius:8px;
    box-shadow:0 6px 18px rgba(0,0,0,0.14);padding:0.25em;display:flex;flex-direction:column}
  .cs-menu[hidden]{display:none}
  .cs-menu .item{text-align:left;border:none;background:none;cursor:pointer;font:inherit;font-size:0.92rem;color:var(--body);
    padding:0.45em 0.6em;border-radius:6px}
  .cs-menu .item:hover{background:var(--hover)}
  .cs-menu .item:disabled{opacity:0.45;cursor:default;background:none}
  .cs-menu .item.danger{color:var(--danger)}
  .cs-empty{margin:0;padding:1.2rem;border:1px dashed var(--border);border-radius:12px;color:var(--muted)}
  /* The languages: as many columns as there is room for. */
  .cs-languages{display:grid;grid-template-columns:repeat(auto-fill,minmax(250px,1fr));gap:2px 14px;margin:0 0 2rem}
  .cs-languages label{display:grid;grid-template-columns:18px minmax(0,1fr);gap:0 8px;align-items:center;
    padding:5px 8px;border-radius:6px;cursor:pointer}
  .cs-languages label:hover{background:var(--panel)}
  .cs-languages input{margin:0}
  .cs-languages .n{font-weight:600}
  .cs-languages .f{grid-column:2;font-family:ui-monospace,SFMono-Regular,Menlo,monospace;font-size:0.8rem;color:var(--muted);
    overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
  /* The dialogs' own fields. */
  .ui-modal label{display:block;margin:0 0 0.7em;font-size:0.9rem;color:var(--body)}
  .ui-modal input[type=text]{display:block;width:100%;box-sizing:border-box;margin-top:0.25em;padding:0.45em 0.6em;
    border:1px solid var(--border);border-radius:6px;font:inherit}
  .ui-modal .cs-err{color:var(--danger);font-size:0.9rem;min-height:1.2em}
  #cs-import-modal{width:min(640px,94vw)}
  .cs-import-list{max-height:50vh;overflow:auto;border:1px solid var(--line);border-radius:8px}
  .cs-import-list:empty{display:none}
  .cs-import-list label{display:grid;grid-template-columns:18px minmax(6rem,12rem) minmax(0,1fr);gap:8px;align-items:center;
    margin:0;padding:5px 10px;border-top:1px solid var(--line);cursor:pointer}
  .cs-import-list label:first-child{border-top:none}
  .cs-import-list label.kept{color:var(--faint);cursor:default}
  .cs-import-list .n{font-weight:600;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
  .cs-import-list .p{font-family:ui-monospace,SFMono-Regular,Menlo,monospace;font-size:0.82rem;color:var(--muted);
    overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
  .cs-import-all{display:flex;gap:8px;margin:0 0 0.6em}
  .ui-modal .cs-import-all .cs-btn{border:1px solid var(--border);background:var(--surface);padding:0.3em 0.7em;font-size:0.88rem}
  .cs-toast{position:fixed;bottom:20px;right:20px;z-index:1700;background:#111827;color:#fff;padding:10px 14px;border-radius:6px;
    opacity:0;transform:translateY(10px);transition:.2s;pointer-events:none}
  .cs-toast.show{opacity:1;transform:none}
</style>
{% include "_nav.html" %}
<main class="cs-main">
  <h1>Commander</h1>
  <h2>Favorites</h2>
  <p class="cs-about">The directories that the <a href="/commander">Commander</a> goes to from
    <b>Favorites</b> in its Action wizard, in this order. The first ten have a digit as their key there.
    Drag a row to move it.</p>
  <div class="cs-actions">
    <button type="button" class="cs-btn" id="cs-add">+ Add favorite</button>
    {% if import_source %}<button type="button" class="cs-btn" id="cs-import">Import from {{ import_source }}</button>{% endif %}
  </div>
  <ol class="cs-list" id="cs-list"></ol>
  <p class="cs-empty" id="cs-empty" hidden>There are no favorites yet.</p>
  <h2>Colored languages</h2>
  <p class="cs-about">The inspector colors the raw text of these files. A change is seen when the
    <a href="/commander">Commander</a> is loaded again.</p>
  <div class="cs-languages" id="cs-languages"></div>
</main>

<div class="cs-menu" id="cs-menu" role="menu" hidden></div>

<div class="ui-modal-backdrop" id="ui-modal-backdrop" hidden></div>

<div class="ui-modal" id="cs-add-modal" hidden>
  <h3>Add favorite</h3>
  <label>Path<input type="text" id="cs-add-path" placeholder="/a/directory, or ~/one at home" autocomplete="off" spellcheck="false"></label>
  <label>Name<input type="text" id="cs-add-name" placeholder="The directory's own name" autocomplete="off"></label>
  <div class="cs-err" id="cs-add-err"></div>
  <div class="modal-actions">
    <button type="button" class="btn-cancel" id="cs-add-cancel">Cancel</button>
    <button type="button" class="btn-primary" id="cs-add-confirm" disabled>Add</button>
  </div>
</div>

<div class="ui-modal" id="cs-text-modal" hidden>
  <h3 id="cs-text-title"></h3>
  <input type="text" id="cs-text-input" autocomplete="off" spellcheck="false">
  <div class="cs-err" id="cs-text-err"></div>
  <div class="modal-actions">
    <button type="button" class="btn-cancel" id="cs-text-cancel">Cancel</button>
    <button type="button" class="btn-primary" id="cs-text-confirm" disabled></button>
  </div>
</div>

<div class="ui-modal" id="cs-remove-modal" hidden>
  <h3>Remove favorite</h3>
  <p id="cs-remove-msg"></p>
  <div class="modal-actions">
    <button type="button" class="btn-cancel" id="cs-remove-cancel">Cancel</button>
    <button type="button" class="btn-danger" id="cs-remove-confirm">Remove</button>
  </div>
</div>

<div class="ui-modal" id="cs-import-modal" hidden>
  <h3>Import from {{ import_source or 'the file manager' }}</h3>
  <p id="cs-import-msg"></p>
  <div class="cs-import-all" id="cs-import-all" hidden>
    <button type="button" class="cs-btn" id="cs-import-every">Check all</button>
    <button type="button" class="cs-btn" id="cs-import-none">Check none</button>
  </div>
  <div class="cs-import-list" id="cs-import-list"></div>
  <div class="cs-err" id="cs-import-err"></div>
  <div class="modal-actions">
    <button type="button" class="btn-cancel" id="cs-import-cancel">Cancel</button>
    <button type="button" class="btn-primary" id="cs-import-confirm" disabled>Import</button>
  </div>
</div>

<div class="cs-toast" id="cs-toast"></div>
<script src="/static/commander-settings.js?v={{ page_js_v }}"></script>
"""


@app.route("/settings/commander")
def commander_settings_page() -> str:
    return render_template_string(COMMANDER_SETTINGS_TEMPLATE, page_js_v=_page_js_version(),
                                  import_source=system_favorites.source())
