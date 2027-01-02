"""The Settings area: its list of pages, and the frame they are shown in.

Settings is laid out like the System Settings of a Mac: the sidebar has one
Settings item (the gear, at its bottom), and a Settings page has a second
column beside the sidebar that lists every area of Settings, with a bar along
the top that names the area that is shown ("Settings › Doctor").

An area may belong to a group, such as Models or Benchmark: the column lists
a group's areas under its name, and the bar names it too ("Settings › Models
› Groups"). A group is only a heading; it has no page of its own.

Within a group, areas may share a fold, as the Voice pages of the Developer
group do: the column shows the fold's name, which opens on a click to its
pages and is open already while one of them is shown.

Every area is served at /settings/<slug>, and an area of a group at
/settings/<group slug>/<slug> (with the fold's slug between them if it is in
one). To add one: append it to
`SETTINGS_AREAS` and register its view at that path with the endpoint named
here. The shared nav (`_nav.html`) puts the frame on any page whose endpoint
is in this list, so the page itself only includes `_nav.html` as every page
does.

The frame is fixed in place, as the sidebar is, and makes room for itself
with the body's padding: a page keeps its own layout, a full-height one
included.
"""

from dataclasses import dataclass


@dataclass(frozen=True)
class SettingsArea:
    slug: str       # its URL after /settings/: "doctor", "models/groups"
    endpoint: str   # the Flask endpoint of its view
    title: str
    hint: str       # a line on what it is for
    group: str = ""  # the heading it is listed under; "" for none
    fold: str = ""   # the fold within its group it is listed in; "" for none


SETTINGS_AREAS: tuple[SettingsArea, ...] = (
    SettingsArea("general", "settings_general_page", "General",
                 "Every area of Settings, with a line on what each is for"),
    SettingsArea("appearance", "settings_appearance_page", "Appearance",
                 "Color mode, accent color and font size"),
    SettingsArea("profile", "profile_page", "Profile",
                 "The record of each person: name, language, formats, contact"),
    SettingsArea("prompt", "prompt_page", "Prompt",
                 "System prompts for the models, kept in versions"),
    SettingsArea("bridges", "bridges_page", "Bridges",
                 "Connections between chatrooms and outside chat services"),
    SettingsArea("commander", "commander_settings_page", "Commander",
                 "The favorite directories the Commander goes to"),
    SettingsArea("configuration", "config_page", "Configuration",
                 "The app's configuration, with where each value comes from"),
    SettingsArea("doctor", "doctor_page", "Doctor",
                 "Checks whether the app's environment is healthy"),
    # A group's areas follow one another, after the areas of no group.
    SettingsArea("models/configs", "models_page", "Configs",
                 "Each configured model: its provider, name and options", "Models"),
    SettingsArea("models/groups", "modelgroups_page", "Groups",
                 "Ordered lists of models; the first that works is used", "Models"),
    SettingsArea("models/agent-models", "agent_models_page", "Agent models",
                 "Which model group each agent and each task uses", "Models"),
    SettingsArea("benchmark/basic", "benchmark_basic_page", "Basic",
                 "Short tasks with a known answer", "Benchmark"),
    SettingsArea("benchmark/unified-diff", "benchmark_unified_diff_page", "Unified diff",
                 "Test whether model overrides produce valid patches", "Benchmark"),
    SettingsArea("benchmark/python-substitution", "benchmark_python_substitution_page", "Python substitution",
                 "Test Python programs that edit a numbered checklist", "Benchmark"),
    SettingsArea("benchmark/kanban", "benchmark_kanban_page", "Kanban",
                 "Moving tasks on a kanban board", "Benchmark"),
    SettingsArea("benchmark/mcp", "benchmark_mcp_page", "MCP",
                 "Calling tools from an MCP server", "Benchmark"),
    SettingsArea("benchmark/prompts", "benchmark_prompts_page", "Prompt lab",
                 "Evolve and compare system prompts on a local model", "Benchmark"),
    SettingsArea("benchmark/story", "benchmark_story_page", "Story",
                 "Writing a story to a brief", "Benchmark"),
    SettingsArea("benchmark/edit-document", "benchmark_editdocument_page", "Edit document",
                 "Editing a document as instructed", "Benchmark"),
    SettingsArea("benchmark/vision", "benchmark_vision_page", "Vision",
                 "Questions about images", "Benchmark"),
    # A fold's areas follow one another too.
    SettingsArea("developer/voice/tts-kokoro", "demo_tts_kokoro", "TTS kokoro",
                 "Text to speech with Kokoro", "Developer", "Voice"),
    SettingsArea("developer/voice/tts-lfm3", "demo_tts_lfm3", "TTS lfm3",
                 "Text to speech with LFM3", "Developer", "Voice"),
    SettingsArea("developer/voice/stt-whisper", "demo_stt_whisper", "STT whisper",
                 "Speech to text with Whisper", "Developer", "Voice"),
    SettingsArea("developer/voice/stt-gemma4", "demo_stt_gemma4", "STT gemma4",
                 "Speech to text with Gemma 4", "Developer", "Voice"),
    SettingsArea("developer/voice/stt-lfm3", "demo_stt_lfm3", "STT lfm3",
                 "Speech to text with LFM3", "Developer", "Voice"),
    SettingsArea("developer/voice/echo", "demo_voice_echo", "Echo",
                 "Speak, and hear it said back: speech to text, then text to speech",
                 "Developer", "Voice"),
    SettingsArea("developer/voice/clone", "demo_tts_dotstts", "Clone",
                 "Text to speech in a cloned voice", "Developer", "Voice"),
    SettingsArea("developer/multimodal", "demo_multimodal", "Multimodal",
                 "Try a local model on an image or an audio file", "Developer"),
)

SETTINGS_ENDPOINTS: frozenset[str] = frozenset(a.endpoint for a in SETTINGS_AREAS)


@dataclass(frozen=True)
class SettingsFold:
    title: str
    areas: tuple[SettingsArea, ...]

    @property
    def endpoints(self) -> frozenset[str]:
        return frozenset(a.endpoint for a in self.areas)


def column_sections(
    areas: tuple[SettingsArea, ...] = SETTINGS_AREAS,
) -> list[tuple[str, list[SettingsArea | SettingsFold]]]:
    """The column as it is drawn: (group, entries) in the order listed, an
    entry being an area or a fold of areas."""
    sections: list[tuple[str, list[SettingsArea | SettingsFold]]] = []
    for area in areas:
        if not sections or sections[-1][0] != area.group:
            sections.append((area.group, []))
        entries = sections[-1][1]
        if not area.fold:
            entries.append(area)
        elif entries and isinstance(entries[-1], SettingsFold) and entries[-1].title == area.fold:
            entries[-1] = SettingsFold(area.fold, entries[-1].areas + (area,))
        else:
            entries.append(SettingsFold(area.fold, (area,)))
    return sections


SETTINGS_SECTIONS = column_sections()


# Outline icons for the top-level areas, in a 24 x 24 view box.
SETTINGS_ICONS = {
    "general": "M3 3h7v7H3z M14 3h7v7h-7z M3 14h7v7H3z M14 14h7v7h-7z",
    "appearance": "M12 3a9 9 0 1 0 0 18 9 9 0 1 0 0-18 M12 3v18 M15 6v12 M18 7v10",
    "profile": "M16 8a4 4 0 1 1-8 0 4 4 0 1 1 8 0 M4 21a8 7 0 0 1 16 0",
    "prompt": "M4 3h16v14H9l-5 4z M8 8h8 M8 12h5",
    "bridges": "M10 14a5 5 0 0 1 0-7l3-3a5 5 0 0 1 7 7l-2 2 M14 10a5 5 0 0 1 0 7l-3 3a5 5 0 0 1-7-7l2-2",
    "commander": "M3 5h18v14H3z M12 5v14 M6 9h3 M15 9h3",
    "configuration": "M3 7h3m5 0h10 M3 17h10m5 0h3 M11 7a2.5 2.5 0 1 1-5 0 2.5 2.5 0 1 1 5 0 M18 17a2.5 2.5 0 1 1-5 0 2.5 2.5 0 1 1 5 0",
    "doctor": "M2 12h5l3-9 4 18 3-9h5",
}


# Widths are the sidebar's rail (52px, from _nav.html) and this column.
SETTINGS_SHELL_TEMPLATE = """
<style>
  /* Room for the bar on top and the column on the left. Border-box, so a
     page that is 100vh high stays that high with the bar's padding in it. */
  html body{padding-left:272px;padding-top:52px;box-sizing:border-box}
  /* Under the sidebar, which opens over the page, and under a page's
     menus and dialogs. */
  .pp-set-head{position:fixed;top:0;left:52px;right:0;height:52px;z-index:900;box-sizing:border-box;
          display:flex;align-items:center;gap:8px;padding:0 20px;background:var(--surface);
          border-bottom:1px solid var(--line);font-family:system-ui,sans-serif;font-size:0.94rem;font-weight:600;color:var(--text)}
  /* Its own margins, whatever a page sets for header and a. */
  .pp-set-head a{margin:0;color:var(--muted);text-decoration:none;font-weight:500}
  .pp-set-head a:hover{color:var(--text)}
  .pp-set-head .pp-set-sep{color:var(--faint);font-weight:400}
  .pp-set-head .pp-set-grp{color:var(--muted);font-weight:500}
  .pp-set-col{position:fixed;top:52px;left:52px;bottom:0;width:220px;z-index:900;box-sizing:border-box;
          display:flex;flex-direction:column;gap:2px;padding:14px 10px;overflow-y:auto;
          background:var(--panel);border-right:1px solid var(--line);font-family:system-ui,sans-serif}
  /* Its rows keep their height when the column overflows and scrolls. */
  .pp-set-col>*{flex:0 0 auto}
  .pp-set-col a{display:flex;align-items:center;gap:10px;padding:8px 10px;border-radius:8px;color:var(--body);text-decoration:none;
          font-size:0.92rem;font-weight:500;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
  .pp-set-col a:hover{color:var(--text);background:var(--hover)}
  .pp-set-col a.pp-active{color:var(--accent-strong);font-weight:600;background:var(--selected)}
  .pp-set-col a svg{flex:none;stroke:currentColor;fill:none;stroke-linecap:round;stroke-linejoin:round;stroke-width:1.7}
  @media (max-width:760px){
    /* The Settings breadcrumb opens the full list on General. */
    html body{padding-left:52px}
    .pp-set-col{display:none}
    .pp-set-head{padding:0 12px;gap:5px;flex-wrap:wrap;align-content:center;font-size:.85rem}
  }
  /* A group begins below a line, with its name. */
  .pp-set-col .pp-set-group{margin:10px 4px 0;padding:12px 8px 4px;border-top:1px solid var(--line);
          color:var(--faint);font-size:0.75rem;font-weight:600;
          text-transform:uppercase;letter-spacing:0.04em;white-space:nowrap}
  .pp-set-col details.pp-set-fold>summary{display:flex;align-items:center;justify-content:space-between;
          padding:7px 12px;border-radius:8px;color:var(--body);font-size:0.92rem;font-weight:500;
          cursor:pointer;list-style:none;-webkit-user-select:none;user-select:none}
  .pp-set-col details.pp-set-fold>summary::-webkit-details-marker{display:none}
  .pp-set-col details.pp-set-fold>summary:hover{color:var(--text);background:var(--hover)}
  .pp-set-col details.pp-set-fold>summary svg{fill:none;stroke:currentColor;stroke-width:1.7;
          stroke-linecap:round;stroke-linejoin:round;opacity:0.7;transition:transform 0.15s ease}
  .pp-set-col details.pp-set-fold[open]>summary svg{transform:rotate(90deg)}
  /* A fold's pages, under it, as a group's pages are in the sidebar. */
  .pp-set-col .pp-set-fold-menu{display:flex;flex-direction:column;gap:1px;margin:2px 0 4px 14px;
          padding-left:8px;border-left:1px solid var(--line)}
  @media (prefers-reduced-motion: reduce){
    .pp-set-col details.pp-set-fold>summary svg{transition:none}
  }
</style>
{% set pp_set_here = settings_areas | selectattr('endpoint', 'equalto', request.endpoint) | first %}
<header class="pp-set-head">
  <a href="{{ url_for(settings_areas[0].endpoint) }}">Settings</a>
  <span class="pp-set-sep" aria-hidden="true">›</span>
  {% if pp_set_here.group %}<span class="pp-set-grp">{{ pp_set_here.group }}</span>
  <span class="pp-set-sep" aria-hidden="true">›</span>{% endif %}
  {% if pp_set_here.fold %}<span class="pp-set-grp">{{ pp_set_here.fold }}</span>
  <span class="pp-set-sep" aria-hidden="true">›</span>{% endif %}
  <span>{{ pp_set_here.title }}</span>
</header>
<nav class="pp-set-col" aria-label="Settings">
  {% macro pp_set_link(area) %}<a href="{{ url_for(area.endpoint) }}" class="{{ 'pp-active' if area.endpoint == request.endpoint }}" title="{{ area.hint }}"{% if area.endpoint == request.endpoint %} aria-current="page"{% endif %}>
    {%- if area.slug in settings_icons %}<svg viewBox="0 0 24 24" width="17" height="17" aria-hidden="true"><path d="{{ settings_icons[area.slug] }}"/></svg>{% endif -%}
    {{ area.title }}</a>{% endmacro %}
  {% for group, entries in settings_sections %}
  {% if group %}<div class="pp-set-group">{{ group }}</div>{% endif %}
  {% for entry in entries %}
  {% if entry.areas is defined %}
  <details class="pp-set-fold" {{ 'open' if request.endpoint in entry.endpoints }}>
    <summary>{{ entry.title }}<svg viewBox="0 0 24 24" width="14" height="14" aria-hidden="true"><path d="M9 6l6 6-6 6"/></svg></summary>
    <div class="pp-set-fold-menu">
      {% for area in entry.areas %}{{ pp_set_link(area) }}
      {% endfor %}
    </div>
  </details>
  {% else %}
  {{ pp_set_link(entry) }}
  {% endif %}
  {% endfor %}
  {% endfor %}
</nav>
<script>
  // The page that is shown is in sight in the column, also when it is far
  // down a column that scrolls.
  (function () {
    var here = document.querySelector('.pp-set-col a.pp-active');
    if (here) { here.scrollIntoView({block: 'nearest'}); }
  })();
</script>
"""
