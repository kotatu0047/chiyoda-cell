---
name: no-commercial-libraries
description: "The chiyoda project is an unfunded solo project, so only free/OSS libraries may be proposed; legacy .xls support is out of scope."
metadata: 
  node_type: memory
  pinned: true
  originSessionId: e2b78688-53b1-4bee-8262-3b7bce417f95
  modified: 2026-09-11T15:13:49.360Z
---

The user is building the chiyoda project (an Excel-compatible, local-first spec tool described in `local-first-spec-tool-plan.md`) as an individual developer with no funding. They stated that commercial libraries cannot be used. When recommending libraries, components, or engines (spreadsheet grids, formula engines, OOXML libraries, installers, signing, etc.), propose only free and open-source options with licenses usable by a solo developer, and check the license of anything that has a paid "Pro" tier so that the design does not quietly depend on a paid feature. Earlier, a recommendation built around commercial .NET spreadsheet components had to be withdrawn for this reason.

The user also intends to sell the finished product to SIer companies (stated in their product overview memo). Because of that, prefer permissive licenses such as MIT or Apache-2.0, and point out the impact before adopting copyleft (GPL or AGPL) dependencies.

The user also said legacy binary `.xls` (BIFF) support is not required; Excel compatibility work targets `.xlsx` (Open XML) only.
