# Banner studio verification — 2 January 2027

Local release build: GNU Rust + Trunk, successful. Rust unit tests: 94 passed.

- editor.json: add, content edit, position, font, requested large size, undo/redo, reload and delete on 360/390/430 px in light/dark. Oversized styles may be rejected while retaining valid placement.
- photos.json: 36 synthetic white/black/checkerboard image, dim 0/100, viewport/theme combinations. Verifies image presence, adaptive ink and no overflow; this is not a pixel contrast certification.
- selection.json: two labels, independent font choice and pointer drag against the protected profile area.
- parity.json: legacy layout migration, global text size 125%, resize 430/390/360. Home and Studio retain profile overlay and matching content. At 430 px Home's scroll container is 2.375 px narrower; profile width differs by 1.156 px and height by 0.438 px. At 360/390 px geometry matches.

Browser: desktop Microsoft Edge with mobile viewport dimensions. No connected Android device; force-stop/restart and real-photo testing on Android have not been performed.

Final follow-up: sentence-case field labels compute to 14 px, and autosave.json confirms selected-label content survives reload after input alone, without blur. Release build and all 94 unit tests were rerun successfully.
