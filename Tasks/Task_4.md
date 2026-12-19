# Task 4: App detail page

**Status:** Completed

**What to build:** Clicking a list row (not the button) opens the app page:
big app name, screenshots (horizontal scroll), description, **Start** and
**Stop** buttons (both shown, only one enabled at a time based on live
status), and a back button to the list. Start/Stop call the same
`launch_app`/`stop_app` commands as the list; both pages stay in sync.

**Blocked by:** Task 3

**Acceptance criteria**
- [x] Row click navigates to the app page; back returns to the list.
- [x] Page shows big name, screenshots, description.
- [x] When stopped: Start enabled, Stop disabled — and vice versa when
      running; state flips live (~2 s) without reloading.
- [x] Starting from the app page, the list page also shows running state.
