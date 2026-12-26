# Plan — NL-to-SQL Draft Review (screen 19)

## Source

Stitch screen 35 ("NL-to-SQL Draft Review"), listed as app screen 19 in
`/mnt/project-files/stitch-ui/SCREENS.md`:

> Agent soạn SQL trong khung chat → Tab draft riêng, sửa, chèn vào editor, bỏ
> (the Agent already composes SQL in the chat panel; missing: a separate
> draft, editing it, inserting it into the editor, discarding it)

## Current behavior (before this change)

The Agent's only SQL-authoring tool is `PatchQuery`, which raises an
`ApplyPatch` confirmation in the chat panel showing a read-only "Current
SQL" / "Proposed SQL" diff. Clicking "Apply Change" calls
`AgentPanel::apply_patch`, which mutates the *currently active* query tab
in place (`QueryWorkbench::replace_document`) and reports
`PatchApplied` back to the orchestrator. There is no way to edit the
proposal first, and no way to review it without it landing straight in the
tab you had open.

## Change

Keep the `ApplyPatch` tool/confirmation plumbing (core + runtime are
untouched), but rebuild only the `ApplyPatch` branch of the confirmation
card in `crates/gpui-app/src/agent/confirmation_view.rs`:

- An editable multi-line SQL draft (`gpui_kit::component::input::Textarea`
  bound to a new `AgentPanel::patch_draft: Option<Entity<TextareaState>>`),
  seeded from the proposal's `proposed` text and reseeded whenever a new
  `run_id` arrives so edits never leak across unrelated proposals
  (`ensure_patch_draft`, called once per render from `view::ensure_inputs`).
  The original query is still shown above it for context when non-empty.
- "Insert into editor" opens the (possibly edited) draft as a **new** query
  tab via the existing `QueryWorkbench::open_sql` (never the active tab),
  then reports the tool call as rejected (`confirm_action(false, …)`) since
  the patch was not applied to the document the orchestrator tracked.
- "Discard" does the same reject, with no document mutation at all.
- Both paths mean the agent's tracked document never changes for this tool
  call — only a reject/approve pair exists at the protocol level, and this
  feature intentionally always takes the reject path while still handing
  the user a ready-to-review, ready-to-run SQL tab locally.

No core/runtime changes: `AgentConfirmationKind::ApplyPatch`,
`AgentToolOutput::PatchPreview`/`PatchApplied`, and the orchestrator's patch
validation are unchanged.

## Scope cut from the Stitch mock

Screen 35 is a full dedicated workspace layout (schema nav + center draft
pane + right "uncertainty" inspector, as its own view replacing the normal
query workbench). The app's Agent output is a chat-panel confirmation card,
not a full-workspace mode switch, so this reuses that existing surface
(consistent with how every other screen in this series adapts Stitch mocks
to the app's actual component architecture) instead of building a new
top-level workspace section. The "Execution Guard" copy ("Drafts are never
executed automatically…") is kept as plain text under the draft box instead
of a separate right-hand inspector panel.

## Deterministic screenshot support

Added `DB_PRO_CAPTURE_STATE=agent_patch_draft`
(`crates/gpui-app/src/app/capture.rs`), which opens the Agent section and
calls a new `AgentPanel::seed_capture_patch_draft` (in `agent/document.rs`)
that synthesizes a sample `ApplyPatch` confirmation + seeded draft textarea
directly, mirroring the existing `seed_capture_failed_transaction` /
`seed_capture_rollback_review` pattern in `query_workbench/recovery.rs`.
This avoids standing up a real LLM tool-call round trip just to reach this
card for a screenshot.
