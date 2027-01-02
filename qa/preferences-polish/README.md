Preferences and interaction polish — 2027-01-02

Direction: keep Stellarium's type, accent and artwork; quiet neutral controls and clear surface/text selection states.

Edge / Playwright: 360, 390, 430px; light/dark; 125% text. Six flows pass without horizontal overflow or runtime errors: group filtering, only changed, toggle/count, save/apply/delete preset, group reset, reload persistence, keyboard focus and search deep-link. JSON records actual computed styles. Search and keyboard focus have no outline/ring; keyboard focus retains an underline and surface change. Theme preview navigation tested at radii 0/4/20/28 with clipped contents and no outer shadow. Contact sheet shows 360px at large text.

Run scripts with playwright-core installed and Edge available. Default QA_URL is http://127.0.0.1:8145 (serve a release build there). preferences-polish.cjs writes JSON and screenshots into the current directory.

No Android device or native restart test. Settings follow-up instructions were not included in this task.

Additional release check: 4 held active tab buttons plus 36 navigation combinations (light/dark/black, floating/docked, vibrant on/off, radius 0/4/28) pass. These retain the application's docked corner shape; only overflow containment is shared. See interaction-extra.json.
