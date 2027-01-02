# Gajae-Code 0.24.1 samples

Sessions of a program of Pi's family whose header is past version 3, read by Pi's reader (`tests/it/pi_family.rs`).

`session.jsonl` is the synthetic conversation every agent's contract sample holds, in the records gjc 0.24.1 writes.
`renamed.jsonl` is a session a real gjc 0.24.1 wrote on macOS on 2026-12-29, in a home of its own and against a scripted stand-in model: `/new`, `/rename` three times, `/thinking high` (no command of gjc's, so a prompt) and `/model`.
The expected values in the test are what these records say, read by eye.

What was changed: the checkout is `/work/app` (a test puts its own folder there), the home is `/home/u`, and gjc's `workflow-intent-diff` and `service_tier_change` records are left out.
