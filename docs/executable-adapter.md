# Executable adapter

The goal is to read each player's own executable, regardless of its version,
while applying the engine's 1.4 rules. Executable addresses in game logic serve
as stable 1.4 data keys. They are separate from native addresses and file offsets
in the player's copy; no native code is executed.

When data is absent at its 1.4 location, the adapter must locate it by content
and structure, or derive it from another representation in the player's own
files. Known-build metadata can accelerate this process. An unfamiliar hash
must never be a reason to refuse a build. The distributed engine includes no
original payload in its code, signatures, or packaged resources. Recovered data
lives in memory for the user's session.

Ambiguous bindings must fail instead of selecting the first plausible match.
Missing optional features should degrade with a clear notice. Missing essential
city or simulation definitions should identify the specific dependency that
prevents that city from loading.

The initial implementation supplies the raw PE parser, schema contracts, and
resolver facade. Existing reads use an explicit identity view that preserves the
current 1.4 layout. A resolved view reads only registered schema regions, backed
by the user's file or owned normalization/derivation results with source
provenance. Native identities can include virtual zero-fill storage, while
payload reads require initialized bytes. Reads cannot cross schema boundaries.

Known-build metadata, structural discovery, registration decoders, controller
roles, and capability notices still need their own integrations and acceptance
checks. This foundation does not establish older-version compatibility.
