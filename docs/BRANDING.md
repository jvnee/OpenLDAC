# Marks and motion

The primary mark is a seven-bar waveform. The secondary mark is four overlapping
glass panels, rebuilt as vector geometry from the supplied concept.

- [Signal SVG](assets/signal-mark.svg)
- [Glass SVG](assets/glass-mark.svg)
- [Brand study](assets/brand-study.svg)

The SVGs contain their own animation and reduced-motion rules. They do not load
external images, fonts, or scripts. GitHub and other image viewers may display a
static frame instead of animation.

The Windows apps share `app/branding/BrandMotion.cs`. It draws frozen vector
frames, caches them, and updates the running window icon at five frames per
second. Header motion runs at approximately thirty frames per second. Animation
stops when Windows disables client-area animations or enables High Contrast.
Closing the window releases the timer and preference subscription.

These are decorative animations, not measured audio levels. A pinned taskbar icon
stays static when the app is closed; shell caching can also affect icon updates.
Playback does not depend on these animations.

The setup EXE accepts `--export-preview <new-file.png>` to export its current view
without desktop chrome or a pointer. This reads the same setup state as the UI
and does not install, remove, or change a driver. Review exports before publishing:
paired device names can be personal.
