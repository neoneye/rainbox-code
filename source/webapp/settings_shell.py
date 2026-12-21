"""The Settings area: its list of pages, and the frame they are shown in.

Settings is laid out like the System Settings of a Mac: the sidebar has one
Settings item (the gear, at its bottom), and a Settings page has a second
column beside the sidebar that lists every area of Settings, with a bar along
the top that names the area that is shown ("Settings › Doctor").

Every area is served at /settings/<slug>. To add one: append it to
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
    slug: str       # the last part of its URL: /settings/<slug>
    endpoint: str   # the Flask endpoint of its view
    title: str
    hint: str       # a line on what it is for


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
  .pp-set-head a{color:#6c757d;text-decoration:none;font-weight:500}
  .pp-set-head a:hover{color:#1a1a2e}
  .pp-set-head .pp-set-sep{color:#9ca3af;font-weight:400}
  .pp-set-col{position:fixed;top:52px;left:52px;bottom:0;width:220px;z-index:900;box-sizing:border-box;
          display:flex;flex-direction:column;gap:2px;padding:10px 8px;overflow-y:auto;
          background:#fbfbfb;border-right:1px solid #e5e7eb;font-family:system-ui,sans-serif}
  .pp-set-col a{display:block;padding:7px 12px;border-radius:8px;color:#374151;text-decoration:none;
          font-size:0.92rem;font-weight:500;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
  .pp-set-col a:hover{color:#1a1a2e;background:#f1f5f9}
  .pp-set-col a.pp-active{color:#1a1a2e;font-weight:600;background:#eef2ff}
</style>
{% set pp_set_here = settings_areas | selectattr('endpoint', 'equalto', request.endpoint) | first %}
<header class="pp-set-head">
  <a href="{{ url_for(settings_areas[0].endpoint) }}">Settings</a>
  <span class="pp-set-sep" aria-hidden="true">›</span>
  <span>{{ pp_set_here.title }}</span>
</header>
<nav class="pp-set-col" aria-label="Settings">
  {% for area in settings_areas %}
  <a href="{{ url_for(area.endpoint) }}" class="{{ 'pp-active' if area.endpoint == request.endpoint }}" title="{{ area.hint }}">{{ area.title }}</a>
  {% endfor %}
</nav>
"""
