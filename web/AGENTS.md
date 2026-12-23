# Web TypeScript working guide

Read the repository `AGENTS.md` and [documentation map](../docs/README.md) first.
The architecture, UI behavior, design workflow, and verification guides own their respective contracts; this file only points to web code conventions.

- Keep product state in the core as described in [ARCHITECTURE.md](../docs/ARCHITECTURE.md). Use `src/ui.ts` for page-local navigation and transient presentation state; derive the rest from the snapshot in `src/store.ts` and `src/snapshot.ts`.
- Send one typed event for one user intent through `src/actions.ts`. Do not make a component's optimistic view a second authority for a core-owned decision.
- Never edit `src/generated/`: `pnpm --dir web gen:types` writes the frames from `contracts/hided-ws.schema.json` and the moved parts of the snapshot from `contracts/snapshot-types.schema.json`, which the core writes ([contracts/README.md, Snapshot types](../contracts/README.md#snapshot-types)). A part not moved yet is typed by hand in `src/snapshot.ts`; extend that boundary rather than defining competing shapes in components.
- Put reusable interaction rules in a focused `.ts` module beside the screen that uses them. Keep components responsible for rendering and local interaction; reuse `src/components/ui/` and the generated tokens for visual work.
- `src/mobile` draws what the desktop shows with the desktop's parts from `src/components`, at the phone's size through the `size` a part takes, and never a copy of them ([CODE_REVIEW.md, Fragmentation](../docs/CODE_REVIEW.md#2-fragmentation)).
- Put focused `.test.ts` or `.test.tsx` tests beside the module they cover, and browser flows in `web/e2e/` on its private fixtures. Read [TESTING.md](../docs/TESTING.md) before writing or changing a test, and [VERIFICATION.md](../docs/VERIFICATION.md) for the lane that runs it.
- Run `bash scripts/verify-web.sh` from the repository root for web and desktop TypeScript checks. Read [CONTRIBUTING.md](../CONTRIBUTING.md) before delivery for the full gates.

`CLAUDE.md` beside this file is a symlink to this file so both supported runtimes load the same instructions.
