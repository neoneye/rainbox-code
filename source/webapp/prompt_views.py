"""The /settings/prompt page (HTML shell + CSS; the page logic lives in static/prompt.js).

Manages system prompts for LLM personas as a folder tree of versioned prompts.
Every prompt row is one version with its own uuid (deep-linkable via
/settings/prompt?id=<uuid>); cloning is the only way to make a new version, and each
clone links back to the prompt it was based on, so the ancestor chain is the
edit history and the editor pane can 2-way diff against any ancestor.
Persistence is real: the browser-side state (promptFolders / promptItems)
hydrates from GET /prompt/api/tree and saves placement, order and names back
through PUT; creation and deletion are their own endpoints, per
notes/ui-tree-persistence.md (webapp/prompt_api.py → db/prompt.py). Prompt
content is read-only until an explicit Edit → Save (per-prompt PUT). Mirrors
the /git page; desktop-first.
"""
from pathlib import Path

from flask import render_template_string

from .core import app

_PROMPT_JS = Path(__file__).resolve().parent.parent / "static" / "prompt.js"


def _prompt_js_version() -> int:
    """mtime of prompt.js as a cache-buster for the <script src> ?v=."""
    try:
        return int(_PROMPT_JS.stat().st_mtime)
    except OSError:
        return 0


PROMPT_TEMPLATE = """
<!doctype html>
<title>Prompt &mdash; rainbox</title>
<link rel="stylesheet" href="/static/ui-modal.css">
<!-- CodeMirror 5: markdown-highlighted editor with line numbers + soft wrap. -->
<link rel="stylesheet" href="https://cdn.jsdelivr.net/npm/codemirror@5.65.16/lib/codemirror.min.css">
<style>
  body{font-family:system-ui,sans-serif;margin:0;padding:0;height:100vh;display:flex;flex-direction:column;overflow:hidden}
  .muted{color:var(--muted);font-size:0.85rem}
  .prompt-split{flex:1;display:grid;grid-template-columns:260px 1fr;min-height:0}
  .prompt-tree{overflow:auto;min-height:0;border-right:1px solid var(--line);background:var(--panel);padding:10px;font-size:0.9rem}
  .prompt-main{overflow:auto;padding:16px;display:flex;flex-direction:column;min-height:0}
  .prompt-actions{display:flex;gap:6px}
  .prompt-actions button{border:1px solid var(--border);background:var(--surface);color:var(--body);border-radius:6px;
    padding:0.25em 0.6em;font:inherit;font-size:0.78rem;cursor:pointer}
  .prompt-actions button:hover{border-color:var(--accent);color:var(--accent)}
  /* Hairline dividers between the root node, the actions, and the tree (like /cron). */
  .prompt-tree-sep{border:none;border-top:1px solid var(--line);margin:6px 0}
  /* Nested items indent past the parent's label with a guide line, like /cron. */
  .prompt-tree-list,.prompt-tree-list ul{list-style:none;margin:0;padding:0}
  .prompt-tree-list ul{margin-left:0.85em;border-left:1px solid var(--line);padding-left:0.35em}
  /* Tree node rows — folder + leaf — copied from /cron's .cron-node/.cron-job-node. */
  .prompt-node,.prompt-item-node{-webkit-user-select:none;user-select:none}
  /* Rows are anchors (CMD/Ctrl-click opens a new tab) — suppress link styling. */
  .prompt-node{display:flex;align-items:center;gap:4px;padding:8px 4px;border-radius:4px;cursor:pointer;white-space:nowrap;
               color:inherit;text-decoration:none}
  .prompt-node:hover{background:var(--hover)}
  .prompt-node.sel{background:var(--selected);font-weight:600}
  .prompt-ficon{display:inline-flex;align-items:center;color:var(--muted)}
  .prompt-ficon svg{width:15px;height:15px;display:block}
  .prompt-item-node{display:flex;align-items:center;gap:4px;padding:4px 4px;border-radius:4px;cursor:pointer;color:var(--body);
                    text-decoration:none}
  .prompt-item-label{flex:1 1 auto;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
  .prompt-item-node:hover{background:var(--hover)}
  .prompt-item-node.sel{background:var(--selected);font-weight:600}
  /* kebab (3-dot overflow) — hidden until the row is selected; rounded hover. */
  .prompt-kebab{margin-left:auto;flex:0 0 auto;border:none;background:none;cursor:pointer;color:var(--muted);width:1.4rem;height:1.4rem;padding:0;border-radius:5px;display:inline-flex;align-items:center;justify-content:center;visibility:hidden}
  .prompt-node.sel .prompt-kebab,.prompt-item-node.sel .prompt-kebab{visibility:visible}
  .prompt-kebab::before{content:"";width:3px;height:3px;border-radius:50%;background:currentColor;box-shadow:-5px 0 0 currentColor,5px 0 0 currentColor}
  .prompt-kebab:hover{background:var(--selected-hover);color:var(--text)}
  .prompt-menu{position:fixed;z-index:1000;min-width:150px;background:var(--surface);border:1px solid var(--border);border-radius:8px;box-shadow:0 6px 18px rgba(0,0,0,0.14);padding:0.25em;display:flex;flex-direction:column}
  .prompt-menu[hidden]{display:none}
  .prompt-menu .item{text-align:left;border:none;background:none;cursor:pointer;font:inherit;font-size:0.85rem;color:var(--body);padding:0.45em 0.6em;border-radius:6px}
  .prompt-menu .item:hover{background:var(--hover)}
  .prompt-menu .item.danger{color:var(--danger)}
  /* Click-to-rename name display: reads as the node's name (it doubles as
     the pane heading); a hover border + tooltip reveal it opens the rename
     modal. */
  #prompt-node-rename{margin:0 0 8px}
  #prompt-node-rename button{font:inherit;font-size:1.1rem;font-weight:600;color:var(--text);background:none;
    text-align:left;border:1px solid transparent;border-radius:6px;padding:4px 8px;margin-left:-8px;cursor:pointer}
  #prompt-node-rename button:hover{border-color:var(--border);background:var(--panel)}
  #prompt-folder-desc{margin:8px 0;display:flex;gap:6px;align-items:center}
  .prompt-table{border-collapse:collapse;width:100%;font-size:0.9rem}
  .prompt-table th,.prompt-table td{text-align:left;padding:6px 10px;border-bottom:1px solid var(--line);vertical-align:top}
  .prompt-name-cell{white-space:nowrap}
  .prompt-time-cell{white-space:nowrap;font-variant-numeric:tabular-nums}
  #prompt-dates{font-variant-numeric:tabular-nums}
  /* Folder rows carry the tree's folder icon in the Name cell (there is no
     Type column); align it with the text baseline. */
  .prompt-name-cell .prompt-ficon{vertical-align:text-bottom;margin-right:4px}
  /* Editor pane: based-on line, toolbar, then the monospace textarea filling the pane. */
  .prompt-meta{margin:2px 0 8px;display:flex;gap:14px;flex-wrap:wrap;align-items:center}
  .prompt-toolbar{margin:0 0 8px;display:flex;gap:6px;align-items:center}
  .prompt-toolbar button{border:1px solid var(--border);background:var(--surface);color:var(--body);border-radius:6px;
    padding:0.3em 0.8em;font:inherit;font-size:0.85rem;cursor:pointer}
  .prompt-toolbar button:hover{border-color:var(--accent);color:var(--accent)}
  .prompt-toolbar select{font:inherit;font-size:0.85rem;padding:0.25em}
  #prompt-domains{flex:none;margin-bottom:8px;border:1px solid var(--line);border-radius:6px}
  #prompt-editor.editing #prompt-domains{display:none}
  #prompt-domains .prompt-toolbar{padding:6px 10px;margin:0;gap:12px;flex-wrap:wrap}
  #prompt-domains button:disabled{opacity:.6;cursor:default}
  #prompt-domain-toggle{display:flex;align-items:center;gap:8px;margin-right:auto;
    min-width:0;max-width:100%;border:0;background:transparent;padding-left:0;font-weight:600}
  #prompt-domain-toggle::before{content:"▸";color:var(--muted)}
  #prompt-domain-toggle[aria-expanded=true]::before{content:"▾"}
  #prompt-domain-name{font-weight:400;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
  #prompt-domains .domain-tag{display:inline-block;margin:2px 0 2px 6px;padding:1px 6px;
    border:1px solid var(--line);border-radius:5px;background:var(--selected);font-size:.85em;
    font-weight:400;line-height:1.35;vertical-align:baseline;max-width:100%;
    overflow-wrap:anywhere;white-space:normal}
  #prompt-domain-status:empty{display:none}
  #prompt-domain-panel{border-top:1px solid var(--line);overflow:auto;max-height:36vh}
  #prompt-domain-panel p{margin:8px 10px;font-size:.8rem}
  #prompt-domain-panel table{font-variant-numeric:tabular-nums;font-size:.84rem}
  #prompt-domain-panel th:nth-child(n+3),#prompt-domain-panel td:nth-child(n+3){text-align:right}
  #prompt-domain-panel td:nth-child(2){width:100%;overflow-wrap:anywhere;min-width:12em}
  #prompt-domain-panel tr.primary{background:var(--selected);font-weight:600}
  #prompt-domain-panel tr.discarded{color:var(--muted)}
  #prompt-save-btn{background:var(--action);border-color:var(--accent);color:#fff}
  #prompt-save-btn:hover{background:var(--action-hover);color:#fff}
  #prompt-editor{flex:1;display:flex;flex-direction:column;min-height:0}
  #prompt-editor[hidden]{display:none}
  /* Edit mode: the editor (meta line + toolbar + CodeMirror) is raised above
     the shared modal backdrop, so everything else on the page is grayed out
     and non-clickable until Save or Cancel. */
  #prompt-editor.editing{position:relative;z-index:1600;background:var(--surface);border-radius:8px}
  /* Read-only affordance: muted page background behind the text until Edit. */
  #prompt-editor:not(.editing) .CodeMirror{background:var(--panel)}
  /* The CodeMirror editor replaces the (hidden) #prompt-content textarea. */
  #prompt-editor .CodeMirror{flex:1;height:auto;min-height:16em;border:1px solid var(--border);border-radius:6px;
    font-family:ui-monospace,SFMono-Regular,Menlo,Consolas,monospace;font-size:0.88rem;line-height:1.45}
  #prompt-editor .CodeMirror-focused{outline:2px solid var(--accent-border);outline-offset:-1px}
  #prompt-editor .CodeMirror-lines{padding:10px 0}
  #prompt-editor .CodeMirror-placeholder{color:var(--faint)}
  /* A muted return symbol marks every HARD line end; a break without it is a
     soft word-wrap (wrapped continuation rows also carry no line number). */
  #prompt-editor .CodeMirror pre.CodeMirror-line::after{content:"⏎";color:var(--faint)}
  /* Diff view: unified-diff lines in a monospace scroll box. */
  #prompt-diff{flex:1;min-height:0;overflow:auto;border:1px solid var(--border);border-radius:6px;
    font-family:ui-monospace,SFMono-Regular,Menlo,Consolas,monospace;font-size:0.85rem;line-height:1.45;background:var(--surface)}
  #prompt-diff[hidden]{display:none}
  .prompt-diff-line{padding:0 10px;white-space:pre-wrap;word-break:break-word}
  .prompt-diff-line.add{background:var(--success-bg);color:var(--success)}
  .prompt-diff-line.del{background:var(--danger-bg);color:var(--danger)}
  .prompt-diff-line.hunk{background:var(--tint);color:var(--accent-strong)}
  .prompt-diff-line.ctx{color:var(--body)}
  .prompt-diff-line.hdr{color:var(--muted)}
  /* Drag-only "move to top level" strip, sitting right under the tree (like /cron). */
  .prompt-root-drop{display:none;margin-top:8px;padding:8px;border:1px dashed var(--accent-border);border-radius:6px;color:var(--accent);font-size:0.82rem;text-align:center;-webkit-user-select:none;user-select:none}
  .prompt-tree.prompt-dragging-on .prompt-root-drop{display:block}
  .prompt-root-drop.over{background:var(--tint);border-color:var(--accent)}
  /* drag-and-drop affordances — children don't eat drag events; kebab/menu stay clickable. */
  .prompt-node>*,.prompt-item-node>*{pointer-events:none}
  .prompt-node>.prompt-kebab,.prompt-node>.prompt-menu,.prompt-item-node>.prompt-kebab,.prompt-item-node>.prompt-menu{pointer-events:auto}
  .prompt-drop-target{outline:2px solid var(--accent);outline-offset:-2px}
  .prompt-drop-before{box-shadow:inset 0 2px 0 0 var(--accent)}
  .prompt-drop-after{box-shadow:inset 0 -2px 0 0 var(--accent)}
  .prompt-dragging{opacity:0.4}
  .ui-modal label{display:flex;flex-direction:column;gap:3px;font-weight:600;font-size:0.9rem;margin:8px 0}
  .ui-modal input[type=text],.ui-modal textarea{font:inherit;font-weight:400;padding:5px 7px;width:100%;box-sizing:border-box}
  .ui-modal textarea{min-height:5em;resize:vertical}
  /* Button row + button colors come from the shared ui-modal.css
     (.modal-actions / .btn-primary / .btn-cancel). Only .err is page-local. */
  .ui-modal .err{color:var(--danger);font-size:0.85rem;min-height:1em;margin-top:6px}
  .prompt-toast{position:fixed;bottom:20px;right:20px;background:#111827;color:#fff;padding:10px 14px;border-radius:6px;opacity:0;transform:translateY(10px);transition:.2s;pointer-events:none}
  .prompt-toast.show{opacity:1;transform:none}
</style>
{% include "_nav.html" %}
<style>.pp-nav{margin-bottom:0}</style>
<div class="prompt-split" id="prompt-split">
  <div class="prompt-tree" id="prompt-tree">
    <a class="prompt-node" id="prompt-all" href="/settings/prompt">All prompts</a>
    <hr class="prompt-tree-sep">
    <div class="prompt-actions">
      <button onclick="promptAddFolder(false)">+ Folder</button>
      <button onclick="promptAddPrompt()">+ Prompt</button>
    </div>
    <hr class="prompt-tree-sep">
    <ul class="prompt-tree-list" id="prompt-tree-root"></ul>
    <div class="prompt-root-drop" id="prompt-root-drop">&#10515; Move to top level</div>
  </div>
  <div class="prompt-main" id="prompt-main">
    <div id="prompt-node-rename" hidden></div>
    <div id="prompt-folder-desc" hidden></div>
    <div class="prompt-table-wrap" id="prompt-table-wrap">
      <table class="prompt-table">
        <thead><tr><th>Name</th><th>Based on</th><th>Updated</th><th></th></tr></thead>
        <tbody id="prompt-rows"></tbody>
      </table>
    </div>
    <div id="prompt-editor" hidden>
      <div class="prompt-meta">
        <span id="prompt-based-on" class="muted"></span>
        <span id="prompt-dates" class="muted"></span>
      </div>
      <div class="prompt-toolbar">
        <button id="prompt-edit-btn" onclick="promptStartEdit()">Edit</button>
        <button id="prompt-save-btn" onclick="promptSaveEdit()" hidden>Save</button>
        <button id="prompt-cancel-btn" onclick="promptCancelEdit()" hidden>Cancel</button>
        <button id="prompt-newchat-btn" onclick="promptNewChat()">New chat</button>
        <button id="prompt-diff-btn" onclick="promptToggleDiff()">Diff against parent</button>
        <select id="prompt-diff-against" hidden onchange="promptDiffAgainstChanged()"></select>
      </div>
      <section id="prompt-domains" aria-label="Prompt domains" hidden>
        <div class="prompt-toolbar">
          <button id="prompt-domain-toggle" aria-expanded="false" aria-controls="prompt-domain-panel"
                  onclick="promptToggleDomains()">Domains <span id="prompt-domain-name"></span></button>
          <span class="muted" id="prompt-domain-status" role="status"></span>
          <a class="muted" id="prompt-domain-job" hidden>Inspect job</a>
          <button id="prompt-classify" onclick="promptLoadDomains(true)">Classify</button>
        </div>
        <div id="prompt-domain-panel" hidden>
          <table class="prompt-table" id="prompt-domain-table" hidden>
            <thead><tr><th>Selection</th><th>Domain</th>
              <th id="prompt-domain-fitness" title="How well does this label convey the main idea on its own?">Fitness</th>
              <th id="prompt-domain-support" hidden title="Does the prompt provide evidence for this label?">Support</th>
              <th title="Is this a main focus of the task or scene?">Centrality</th>
              <th title="Does the label name the subject precisely?">Specificity</th>
              <th title="Do these words distinguish this prompt from unrelated prompts?">Distinctiveness</th>
              <th title="Does the label capture the goal or motive?">Intent</th>
              <th>Score</th></tr></thead>
            <tbody id="prompt-domain-rows"></tbody>
          </table>
          <p class="muted" id="prompt-domain-fitness-help">
            Fitness measures how well each label conveys the main idea on its own.
            A misleading label scores 1, a minor detail 2, a partial description 3,
            a near-complete description 4 and a complete description 5.
            Unsupported labels cannot qualify regardless of score.</p>
          <p class="muted" id="prompt-domain-old-help" hidden>
            These saved scores include Support. Choose Reclassify to score names and tag groups separately with Fitness.</p>
          <p class="muted" id="prompt-domain-scale">
            1 strong negative · 2 weak negative · 3 neutral · 4 weak positive · 5 strong positive.
            Each rating contributes its value minus 3, for a total of −10 to +10.
            The highest eligible score of zero or more wins. Up to three more eligible nonnegative scores qualify
            as secondary. Ties are settled randomly once per classification.</p>
          <p class="muted" id="prompt-domain-legacy" hidden>
            These scores multiply three ratings. Each must be at least 3 to qualify.
            Choose Reclassify to use five ratings for names and tag groups.</p>
          <p class="muted">New Direct summaries use the primary and secondary domains.</p>
        </div>
      </section>
      <textarea id="prompt-content" spellcheck="false"
                placeholder="Write the system prompt here&hellip;"></textarea>
      <div id="prompt-diff" hidden></div>
    </div>
  </div>
</div>

<div class="ui-modal-backdrop" id="ui-modal-backdrop" hidden></div>

<div class="ui-modal" id="prompt-folder-modal" hidden>
  <h3 id="prompt-folder-title">New folder</h3>
  <label>Name<input type="text" id="prompt-folder-input" placeholder="Folder name"></label>
  <div class="modal-actions">
    <button class="btn-primary" id="prompt-folder-create" onclick="promptAddFolderConfirm()" disabled>Create</button>
    <button class="btn-cancel" onclick="promptCloseFolderModal()">Cancel</button>
  </div>
</div>

<div class="ui-modal" id="prompt-new-modal" hidden>
  <h3>New prompt</h3>
  <label>Name<input type="text" id="prompt-new-input" placeholder="Prompt name"></label>
  <div class="modal-actions">
    <button class="btn-primary" id="prompt-new-create" onclick="promptAddPromptConfirm()" disabled>Create</button>
    <button class="btn-cancel" onclick="promptCloseNewModal()">Cancel</button>
  </div>
</div>

<div class="ui-modal" id="prompt-rename-modal" hidden>
  <h3 id="prompt-rename-title">Rename</h3>
  <label>Name<input type="text" id="prompt-rename-input" autocomplete="off"></label>
  <div class="modal-actions">
    <button class="btn-primary" id="prompt-rename-confirm" onclick="promptConfirmRenameModal()" disabled>Rename</button>
    <button class="btn-cancel" onclick="promptCloseRenameModal()">Cancel</button>
  </div>
</div>

<div class="ui-modal" id="prompt-desc-modal" hidden>
  <h3>Edit description</h3>
  <label>Description<textarea id="prompt-desc-input"></textarea></label>
  <div class="modal-actions">
    <button class="btn-primary" onclick="promptSaveDescription()">Save</button>
    <button class="btn-cancel" onclick="promptCloseDescModal()">Cancel</button>
  </div>
</div>

<div class="ui-modal" id="prompt-delete-modal" hidden>
  <h3 id="prompt-delete-title">Delete</h3>
  <p id="prompt-delete-msg"></p>
  <div id="prompt-delete-name-row" hidden>
    <p style="margin-bottom:0.3em">Type <strong id="prompt-delete-name"></strong> to confirm:</p>
    <input type="text" id="prompt-delete-input" autocomplete="off">
  </div>
  <div class="modal-actions">
    <button type="button" class="btn-cancel" onclick="promptCloseDeleteModal()">Cancel</button>
    <button type="button" class="btn-danger" id="prompt-delete-confirm">Delete</button>
  </div>
</div>

<div class="prompt-toast" id="prompt-toast"></div>
<script src="https://cdn.jsdelivr.net/npm/codemirror@5.65.16/lib/codemirror.min.js"></script>
<script src="https://cdn.jsdelivr.net/npm/codemirror@5.65.16/mode/xml/xml.min.js"></script>
<script src="https://cdn.jsdelivr.net/npm/codemirror@5.65.16/mode/markdown/markdown.min.js"></script>
<script src="https://cdn.jsdelivr.net/npm/codemirror@5.65.16/addon/display/placeholder.min.js"></script>
<script src="/static/prompt.js?v={{ prompt_js_v }}"></script>
"""


@app.route("/settings/prompt")
def prompt_page() -> str:
    return render_template_string(PROMPT_TEMPLATE, prompt_js_v=_prompt_js_version())
