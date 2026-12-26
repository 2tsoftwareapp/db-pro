# Findings — NL-to-SQL Draft Review (screen 19)

## Protocol-level decision: "Insert into editor" rejects the tool call

The `ApplyPatch` tool call only has two outcomes at the orchestrator level:
approved (apply the patch to the document it was computed against) or
rejected. There is no third "the user took a different, local-only action"
outcome in `crates/runtime`/`crates/core`.

Rather than extend the core protocol for this (bigger, cross-cutting change
affecting `AgentConfirmationResult`, the orchestrator, and every provider
integration test), both "Insert into editor" and "Discard" take the reject
path: the document the orchestrator tracked is left untouched either way,
which is the only thing that must stay true for the Agent's turn-taking to
stay correct. The user still gets their SQL, opened as a new tab, ready to
edit further and run explicitly — matching the Stitch design's "Drafts are
never executed automatically" guarantee. If the agent should later be told
"the user opened this in a new tab instead of applying it" (e.g. so it can
adjust its next message), that is a protocol extension for a follow-up, not
this screen.

## No existing agent-level unit tests to extend

`crates/gpui-app/src/agent/` has no `tests/` directory today; the
confirmation/patch flow was previously only covered by core/runtime-level
tests of `AgentWorkflow`/`prepare_patch_preview` (unaffected by this
change) plus manual runtime verification. This change is UI-glue code
(reading a `TextareaState` entity, calling `open_sql`/`confirm_action`) with
no pure/extractable logic worth a `tests/<stem>_tests.rs` file, consistent
with how the rest of `agent/*.rs` is tested in this repo. Runtime
screenshot evidence is the verification instead (see VERIFICATION.md).
