# Public design workflow

This guide owns changes to the public interface, tokens and component library.
[UI_BEHAVIOR.md](UI_BEHAVIOR.md) owns shipped behavior.
[DESIGN_GUIDE.md](DESIGN_GUIDE.md) owns which part a screen is built from and the rules that keep screens alike.
The production gallery is the visual reference; no design board is an input to a change or its review.
A public checkout requires no private repository or design-tool login to build, test or contribute.

## Authorities

- `design/tokens.json` owns numeric values, including Neutral and Hide palettes in Light and Dark.
- `web/src/components/ui` owns reusable parts; `web/src/components` owns product composites.
- `web/src/gallery` renders production components with invented data for review.
- An approved visual proposal defines the intended change; review it against actual captures under the same conditions.

The token generator remains public and is the only implementation of token parsing and web generation.
Run `node scripts/gen-tokens.mjs` after changing tokens.
It generates `web/src/tokens.css` and `web/src/generated/accents.ts`; do not edit those generated files by hand.

## Make a change

1. Read the behavior contract and inspect the production component and gallery before proposing a change.
2. Use the existing tokens, component structure and interaction patterns.
   A new token or visual pattern needs a stated reason and human approval of the proposal before implementation.
3. Keep proposals and run evidence under ignored `agents/runs/<slug>/`.
   For a feature PRD with a visual change, prepare a temporary design alongside the PRD and use the approved proposal as the implementation reference.
   Do not commit scratch boards, captures, browser profiles or review transcripts.
4. Before the rest of the flow is built, draw the proposal's scenes in the relevant gallery scene from production components, so a human reviews the UI early.
   Apply that review's feedback in the same change, and update the owning behavior guide with the implementation.
   Gallery names, counts, paths and content are invented fixtures, never operator data.
5. Run the static checks below and the behavior checks the change touches.
6. Review actual captures and include a representative image in the pull request, following [CONTRIBUTING.md](../CONTRIBUTING.md).

## Visual review

Compare the chosen proposal with the production gallery or an isolated running candidate under the same viewport, theme, language, text scale, content and state.
Check Light and Dark, a narrow width, long Korean text and the largest supported text size where applicable.
Inspect empty, loading, failed, selected, hover and focused states that the change can produce.
Check wrapping, overlap, sideways overflow, stable columns, keyboard focus and legibility.
A gallery proves its own components and synthetic state, not a real user flow, an agent's ACP exchange, native integration or a daemon transition.
Use an isolated candidate for those claims, following [VERIFICATION.md](VERIFICATION.md) and the applicable runtime guide.
Never operate the installed app or the operator's server for QA without authorization.

Private authoring tools may automate comparisons for maintainers, but they do not replace the public behavior contracts or human visual judgment.
A missing private tool is not a reason to omit public visual evidence.
A screenshot exemption names its concrete reason in the pull request for the reviewer to judge.

## Tokens and components

Add a token with both Dark (`value`) and Light (`light`) colors when it is a color.
Use `hide` only when the Hide palette differs, and use aliases instead of restating an existing value.
A neutral or status color also names its palette step under `palette` (`{"value": "--gray-17", "light": "--gray-100"}`, plus `hide` when the token has one); add a step with `"type": "palette"` and its OKLCH only when no existing step fits.
A see-through fill is a `"type": "fill"` token that names a step and an alpha per mode (`{"step": "--gray-100", "alpha": 0.06}`), with no `hide` value; the contrast check composites it over each surface it can sit on ([DESIGN_GUIDE.md](DESIGN_GUIDE.md#tokens-at-a-glance)).
Regenerate the web outputs and use the token through Tailwind classes or CSS custom properties.
Remove a token once no consumer needs it.
For a reusable component, extend the existing part and its gallery states before introducing a sibling implementation.
Keep product composites in `web/src/components` and smaller reusable parts in `web/src/components/ui`.

## Checks

Run `node scripts/check-design-contract.mjs` before delivery.
The public `design-contract.yml` workflow runs this same entrypoint and the contrast regression suite.

- `check-web-tokens.mjs` refuses literal colors, sizes, radii and unchosen Tailwind values in web source, and a second spelling of `break-keep` ([DESIGN_GUIDE.md](DESIGN_GUIDE.md#screen-rules)).
- `check-token-contrast.mjs` checks terminal text and secondary text against their backgrounds, the dialog's text and outer edge against its surface, and each see-through fill composited over every surface it can sit on, in both palettes and modes.
- `check-agent-logos.mjs` checks bundled agent marks against their public registries and asset manifest.
- `check-ui-parts.mjs` refuses a raw control or layer outside `web/src/components/ui` beyond each file's count in `scripts/ui-parts-baseline.json`, and asks for `--update` when a count went down ([DESIGN_GUIDE.md](DESIGN_GUIDE.md#three-rules)).

`node --test scripts/tests/token-contrast.test.mjs scripts/tests/design-contract.test.mjs scripts/tests/gen-tokens.test.mjs scripts/tests/ui-parts.test.mjs` checks contrast policy, staged-source isolation, palette-step generation and the part-count ratchet.
The opt-in `.githooks/pre-commit` invokes `node scripts/check-design-contract.mjs --staged`.
That mode reads staged checker modules, tokens, web sources and agent registries into a temporary directory without changing the index or working tree.
Stage the checker and inputs together; an unstaged repair must never make a broken staged candidate pass.
Static checks prove their stated contracts, not rendering quality or visual approval.
