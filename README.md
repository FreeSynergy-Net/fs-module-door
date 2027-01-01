# fs-module-door

The door of the core: the one place that decides who may do what, and the code every host runs to check it. Two crates:

1. `fs-door-client` (layer 0, linked by every host): checks the signed door stamp of each message locally (signature, audience, connection, peer, boot id, short life on the boot-time counter, rights epoch), listens to the door's signed epoch events, and answers the owner-only question. It implements the `Checker` port of `fs-connection-local`; a handler gets only its `Verified`. Every failure is the same refusal; the reason goes only to the host's audit.
2. `fs-door-service` (the door process): keeps the private signing key in an owner-only file, mints a stamp per connection only after its decider said yes, and signs every rights epoch.

The guard chain (operators) joins as a third crate. Unix first. The shared values come from `fs-kernel-types`, the contract and the OS facts from `fs-connection-local`.

AI participation: written with Claude (Anthropic); see the commit trailers.

Licence: MIT OR Apache-2.0.
