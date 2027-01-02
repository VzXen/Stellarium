# Settings polish — 2027-01-02

Settings now groups controls under App, Notifications, Profiles, Service & recovery, Maintenance, Backup & sharing, and Help & about. Display name, Device information, Root access information, Field guide and their Settings search entries are removed; internal detection is unchanged. Existing actions, switches, layout customization and Reset all profiles remain.

The unslop passes retain Stellarium fonts, themes and icons: 24px section rhythm, quiet icons/surfaces, shorter sentence-case copy, grouped controls and long values below labels on narrow screens. No new artwork or motion.

GNU Trunk release build passed with six existing dead-code warnings. Edge browser QA passed six 360/390/430px light/dark cases at 125% text: groups, removed menus/search entries, preserved search links, navigation/back, switch interaction, hide/show layout, no horizontal overflow, no label clipping and no page errors. Preferences regression passed six cases (preset lifecycle, filters, reset, focus/search and navigation preview). JSON and repeatable scripts are included; scripts need playwright-core and Edge, default local server port8145 (QA_URL overrides).

Toast messages changes immediately but resets after browser reload; verified identical behavior on the public pre-change build 37b8bf7a (false → true → false). This check records the behavior and does not assert persistence. Native daemon persistence and Android restart were not tested; no connected Android device. The change does not modify toggle or host synchronization logic.
