# Secondary / utility apps — why they are excluded by default

## Research basis

Digital-wellbeing literature distinguishes **instrumental** use (goal-directed:
achieving a specific, well-defined task) from **habitual/ritualistic** use
(time-passing without a clear intention):

- Lukoff et al., via the ACM TOCHI systematic review of digital self-control
  tools (2023): habitual use (e.g. scrolling social media to pass time) vs.
  instrumental use (using an app to achieve a specific goal) lead to very
  different experiences, even at identical durations.
- Hiniker et al.: social media, games and news tend to satisfy ritualistic
  motivations, while navigation, health and communication tasks are
  instrumental. Uses-and-gratifications theory makes the same split.
- JMIR Formative Research (2022) and the "screen time" critiques (Kaye et al.
  2020; Orben 2022) warn that boiling wellbeing down to *total* screen time is
  too narrow: not every minute is equal. Counting a 40-second visit to
  Settings, a one-off installer, the calculator or a prayer-times app as
  "distraction" corrupts the signal Tarkiz exists to provide — awareness of
  *habitual* distraction — and erodes trust in the numbers.

## Policy in Tarkiz

System/utilities windows are **secondary**: excluded from tracking by default
on both platforms, but never hidden permanently — any app can be re-enabled
in **Settings → تطبيقات لا تُتتبّع** (the toggle works the other way too).

### Windows (process names, matched case-insensitively)
- Prayer/timers: `adhan`, `adan.exe`, `athaan`, `muezzin`, `prayer`, `salah`,
  `muslimpro`, `athkar`, `timer`, `countdown`
- Shell & system UI: `explorer.exe`, `searchhost`, `searchapp`,
  `startmenuexperiencehost`, `shellexperiencehost`, `textinputhost`, `lockapp`,
  `applicationframehost`, `runtimebroker`, `dwm.exe`, `csrss`, `fontdrvhost`,
  `sihost`, `taskhostw`, `winlogon`, `userinit`, `ctfmon`, `smartscreen`,
  `securityhealth`, `widgetservice`, `widgets.exe`, `dllhost.exe`, `wmiprvse`,
  `consent.exe` (UAC), `credentialuibroker`
- Settings / diagnostics / installers: `systemsettings`, `control.exe`,
  `taskmgr` (Task Manager), `regedit`, `mmc.exe`, `msiexec`,
  `trustedinstaller`, `setup.exe`, `install.exe` (covers `uninstall.exe`),
  `pickerhost` (file-picker host)
- Tarkiz itself.

### Android (packages)
- Prayer, timers/clocks, calculators (`calculator`), file managers
  (`fileexplorer`, `documentsui`, `filemanager`), launchers/home, keyboards,
  SystemUI, permission controller, **Settings** (`com.android.settings`),
  **Security Center** (`securitycenter`), **package installers**
  (`packageinstaller`).
- Note: app *stores* (Play Store, GetApps) stay tracked — browsing a store can
  itself be habitual shopping/scrolling, unlike the system installer dialog.

Applied symmetrically at snapshot time: segments synced from the other
platform are filtered with the same lists (e.g. Windows `adan.exe` segments
never appear on the phone either), so totals agree across devices.

## Deliberately NOT excluded
Browsers, messengers and social apps (tracked, categorised), app stores,
media players, games and office/creative tools. When in doubt we track and
categorise rather than silently drop — the user can ignore anything from
Settings, and every exclusion list is visible there with official names+icons.
