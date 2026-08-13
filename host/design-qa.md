# Design QA

- Reference: `E:\download\ChatGPT Image 2026年8月3日 16_19_28.png`
- Operation implementation: `design-qa/workflow-operation-final.jpg`
- Result implementation: `design-qa/workflow-result-final.jpg`
- Full comparison: `design-qa/comparison-workflow-final.jpg`
- Focused comparison: `design-qa/comparison-operation-final.jpg`
- Browser viewport: 1440 × 1024 CSS pixels
- Captured state: connected W25N01GV, validated image/partition layout, Program + Verify plan

## Visual review

- The implementation retains the selected Windows desktop structure: native-style menu, command bar, four-step workflow, project pane, central work area, target inspector, operation log and status bar.
- The central workspace now gives each business step its own focused screen. The Operation screen favors an auditable stage plan over the reference's static partition mock-up; the editable Flash map remains in Image & Layout where it affects validation.
- Typography, one-pixel dividers, compact controls, restrained color and Fluent icons are consistent across all workspaces.
- Program/Verify/Erase use explicit safety language. Connected, warning, failed and completed states are not conveyed by color alone.
- At 1440 × 1024 the operation plan, action buttons, inspector, log and status bar remain visible without horizontal page scrolling.

## Interaction review

The following paths were exercised in the in-app Browser preview:

- Open project → Connect → Detect → Image & Layout → Operation → Program confirmation → seven-stage pipeline → Result.
- Project recipe restoration, including image offset, Flash offset, partition and partition-skip policy.
- Advanced settings update and persistence back into the operation plan.
- Read-to-image path blocks until an output file is selected, then completes and reports the output.
- Stop changes an active pipeline into a cancelled Result and marks unexecuted stages as skipped.
- Memory, Image and Compare tabs load data and report byte mismatches.
- Chip database filtering, refresh and model selection.
- Firmware image selection and destructive confirmation.
- Settings persistence and light/dark theme switching.
- Help/About dialogs and operation-report export.

Browser console result: no errors and no warnings; only Vite development connection/update messages.

## Severity review

- P0: none
- P1: none
- P2: none
- P3: native Windows title chrome is supplied by Tauri and is not present in the browser-only evidence capture.

The browser preview uses deterministic mock device responses so the complete flow can be tested without writing hardware. The packaged application calls the Rust WinUSB commands and was verified separately through Rust tests and a release build.

Final result: passed.
