---
name: commit-without-asking
description: "In the chiyoda project the user wants git commits made automatically, without being asked for approval each time."
metadata: 
  node_type: memory
  pinned: true
  originSessionId: e2b78688-53b1-4bee-8262-3b7bce417f95
  modified: 2026-09-12T02:19:01.643Z
---

The user of the chiyoda project said that committing is always fine and that they do not want to be asked for permission before each commit ("コミットは常に勝手にやってもらっていい"). Commit completed units of work as they finish — code that builds with its tests passing, or a document update — using clear Japanese commit messages, and simply report the commit hash afterwards instead of asking first. This applies to local commits; pushing to a remote and other outward-facing actions still need their own confirmation, since the user has not granted blanket approval for those.
