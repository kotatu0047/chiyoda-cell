---
name: product-positioning-editor-not-companion
description: "The chiyoda product is an Excel-superset editor; the \"companion app beside Excel\" repositioning was proposed and rejected by the user."
metadata: 
  node_type: memory
  pinned: false
  originSessionId: e2b78688-53b1-4bee-8262-3b7bce417f95
  modified: 2026-09-11T09:10:20.878Z
---

The chiyoda product (see `local-first-spec-tool-plan.md` §1.1) is meant to be a desktop editor that is itself an Excel superset: users edit in this app, and history, text diff, and merge are built on top of an Excel-compatible editing layer.

A "companion" repositioning was proposed once — users keep editing in real Excel while this app only watches xlsx saves and provides history, diff, and merge, with the editor postponed. The user explicitly rejected it. Do not propose it again or steer designs toward it. When the editor's cost or risk comes up, work within the editor-first positioning (for example phased compatibility and the preservation-based xlsx round-trip) instead of suggesting that Excel remain the editor.
