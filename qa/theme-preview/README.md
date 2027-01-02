# Theme preview verification — 2027-01-02

Release build: trunk build --release (GNU stable); success, six existing dead-code warnings.

Edge / Playwright browser verification against the release build:
- 360/390/430 px, light/dark, 100%/125% text: 12 combinations passed, no horizontal overflow or clipping.
- Actual Home banner, CPU governor row and primary navigation are reused. No fabricated monitor values.
- Rose palette, Soft corners, navigation corner radius and text size update immediately; computed typography/color/button style matches Home, navigation stays visible, cloned IDs are removed.
- Studio regression: six width/theme combinations passed add/move/select/font/size/dim/delete/reload, collision and stable banner height checks; no browser errors.

Contact sheet shows 360 px light/dark at 125% text. JSON files contain browser measurements; scripts use playwright-core with installed Edge and QA_URL (default http://127.0.0.1:8145).

Limits: no connected Android device; Android restart and native runtime were not tested. Existing Studio photo tests are prior evidence, not a new photo QA run for this change.
