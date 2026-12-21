"""The Settings area: its list of pages, and the frame they are shown in.

Settings is laid out like the System Settings of a Mac: the sidebar has one
Settings item (the gear, at its bottom), and a Settings page has a second
column beside the sidebar that lists every area of Settings, with a bar along
the top that names the area that is shown ("Settings › Doctor").

An area may belong to a group, such as Models or Benchmark: the column lists
a group's areas under its name, and the bar names it too ("Settings › Models
› Groups"). A group is only a heading; it has no page of its own.

Every area is served at /settings/<slug>, and an area of a group at
/settings/<group slug>/<slug>. To add one: append it to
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


SETTINGS_AREAS: tuple[SettingsArea, ...] = (
    SettingsArea("general", "settings_general_page", "General",
                 "Every area of Settings, with a line on what each is for"),
    SettingsArea("profile", "profile_page", "Profile",
                 "The record of each person: name, language, formats, contact"),
    SettingsArea("prompt", "prompt_page", "Prompt",
                 "System prompts for the models, kept in versions"),
    SettingsArea("bridges", "bridges_page", "Bridges",
                 "Connections between chatrooms and outside chat services"),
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
    SettingsArea("benchmark/kanban", "benchmark_kanban_page", "Kanban",
                 "Moving tasks on a kanban board", "Benchmark"),
    SettingsArea("benchmark/mcp", "benchmark_mcp_page", "MCP",
                 "Calling tools from an MCP server", "Benchmark"),
    SettingsArea("benchmark/story", "benchmark_story_page", "Story",
                 "Writing a story to a brief", "Benchmark"),
    SettingsArea("benchmark/edit-document", "benchmark_editdocument_page", "Edit document",
                 "Editing a document as instructed", "Benchmark"),
    SettingsArea("benchmark/vision", "benchmark_vision_page", "Vision",
                 "Questions about images", "Benchmark"),
)

SETTINGS_ENDPOINTS: frozenset[str] = frozenset(a.endpoint for a in SETTINGS_AREAS)


# Widths are the sidebar's rail (52px, from _nav.html) and this column.
SETTINGS_SHELL_TEMPLATE = """
<style>
  /* Room for the bar on top and the column on the left. Border-box, so a
     page that is 100vh high stays that high with the bar's padding in it. */
  html body{padding-left:272px;padding-top:52px;box-sizing:border-box}
  /* Under the sidebar, which opens over the page, and under a page's
     menus and dialogs. */
  .pp-set-head{position:fixed;top:0;left:52px;right:0;height:52px;z-index:900;box-sizing:border-box;
          display:flex;align-items:center;gap:8px;padding:0 20px;background:#fff;
          border-bottom:1px solid #e5e7eb;font-family:system-ui,sans-serif;font-size:1.05rem;font-weight:600;color:#1a1a2e}
  /* Its own margins, whatever a page sets for header and a. */
  .pp-set-head a{margin:0;color:#6c757d;text-decoration:none;font-weight:500}
  .pp-set-head a:hover{color:#1a1a2e}
  .pp-set-head .pp-set-sep{color:#9ca3af;font-weight:400}
  .pp-set-head .pp-set-grp{color:#6c757d;font-weight:500}
  .pp-set-col{position:fixed;top:52px;left:52px;bottom:0;width:220px;z-index:900;box-sizing:border-box;
          display:flex;flex-direction:column;gap:2px;padding:10px 8px;overflow-y:auto;
          background:#fbfbfb;border-right:1px solid #e5e7eb;font-family:system-ui,sans-serif}
  .pp-set-col a{display:block;padding:7px 12px;border-radius:8px;color:#374151;text-decoration:none;
          font-size:0.92rem;font-weight:500;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
  .pp-set-col a:hover{color:#1a1a2e;background:#f1f5f9}
  .pp-set-col a.pp-active{color:#1a1a2e;font-weight:600;background:#eef2ff}
  .pp-set-col .pp-set-group{margin:14px 12px 4px;color:#9ca3af;font-size:0.75rem;font-weight:600;
          text-transform:uppercase;letter-spacing:0.04em;white-space:nowrap}
</style>
{% set pp_set_here = settings_areas | selectattr('endpoint', 'equalto', request.endpoint) | first %}
<header class="pp-set-head">
  <a href="{{ url_for(settings_areas[0].endpoint) }}">Settings</a>
  <span class="pp-set-sep" aria-hidden="true">›</span>
  {% if pp_set_here.group %}<span class="pp-set-grp">{{ pp_set_here.group }}</span>
  <span class="pp-set-sep" aria-hidden="true">›</span>{% endif %}
  <span>{{ pp_set_here.title }}</span>
</header>
<nav class="pp-set-col" aria-label="Settings">
  {% for area in settings_areas %}
  {% if area.group and (loop.first or loop.previtem.group != area.group) %}<div class="pp-set-group">{{ area.group }}</div>{% endif %}
  <a href="{{ url_for(area.endpoint) }}" class="{{ 'pp-active' if area.endpoint == request.endpoint }}" title="{{ area.hint }}">{{ area.title }}</a>
  {% endfor %}
</nav>
"""
