# Background AI providers

`hide-ai/` is the one boundary through which a Hide feature asks a language model for something in the background.
Every supported agent but Hermes, OpenCode, Gajae-Code and Gajae-Code can answer it; [Providers](ai-providers/providers.md#providers) says why not those three.
Its consumers are the core's agent label analyzer (`hide-core/src/labels/analyzer.rs`), Project Memory extraction under `hide-memory/`, the Start dialog's worktree name, and the suggestion investigation (`hide-core/src/suggestions/investigation/`); later features reuse the same boundary rather than a provider client of their own.
This guide owns the boundary's rules; the code under `hide-ai/src/` and the tests under `hide-ai/tests/` are its executable authority.

This guide is kept as pieces under [docs/ai-providers/](ai-providers/), one file per subject, each naming the code it covers.
Read this table, then the pieces whose Code paths cover what you change.
The headings after the table keep every section name and anchor this file had, so a reference such as `docs/AI_PROVIDERS.md, <section>` still lands here and names its piece.

| Piece | Code |
| --- | --- |
| [The Hide AI boundary and the output language](ai-providers/boundary.md) | `hide-ai/src/lib.rs`, `hide-ai/src/schema.rs`, `hide-core/src/labels/context_label.rs`, `hide-core/src/runtime/output_language.rs`, `hide-memory/src/engine.rs`, `scripts/check-ai-prompt-language.py` |
| [Providers and the text-mode CLIs](ai-providers/providers.md) | `hide-ai/src/registry.rs`, `hide-ai/src/program.rs`, `hide-ai/src/runner.rs`, `hide-ai/src/claude.rs`, `hide-ai/src/codex_home.rs`, `hide-ai/src/omp.rs`, `hide-ai/src/antigravity.rs`, `hide-ai/src/text_cli.rs`, `hide-ai/tests/it/text_clis.rs` |
| [The operator's choice and process ownership](ai-providers/choice-and-process.md) | `hide-ai/src/settings.rs`, `hide-ai/src/process.rs`, `hide-ai/src/item.rs`, `web/src/settings/HideAiTab.tsx`, `web/src/hideAi.ts`, `hide-core/src/model.rs`, `hided/src/demand.rs` |
| [Usage: declarations, limits, history and Hide AI's own count](ai-providers/usage.md) | `hide-agent-adapter/src/usage.rs`, `hide-core/src/usage.rs`, `hide-core/src/usage/limits/`, `hide-core/src/usage_ledger/ai_usage.rs`, `hide-host/src/usage.rs`, `hide-session/tests/it/usage.rs` |
| [Selection, fallback, retries, logging and known gaps](ai-providers/selection-and-gaps.md) | `hide-ai/src/router.rs`, `hide-ai/src/usage_limit.rs`, `hide-ai/src/log.rs` |

## Ownership split

Moved to [The Hide AI boundary and the output language](ai-providers/boundary.md#ownership-split).

### The output language

Moved to [The Hide AI boundary and the output language](ai-providers/boundary.md#the-output-language).

## The suggestion investigation

Moved to [The Hide AI boundary and the output language](ai-providers/boundary.md#the-suggestion-investigation).

## Providers

Moved to [Providers and the text-mode CLIs](ai-providers/providers.md#providers).

## The text-mode CLIs

Moved to [Providers and the text-mode CLIs](ai-providers/providers.md#the-text-mode-clis).

### Oh My Pi

Moved to [Providers and the text-mode CLIs](ai-providers/providers.md#oh-my-pi).

### Antigravity

Moved to [Providers and the text-mode CLIs](ai-providers/providers.md#antigravity).

## The operator's choice

Moved to [The operator's choice and process ownership](ai-providers/choice-and-process.md#the-operators-choice).

### Agent items

Moved to [The operator's choice and process ownership](ai-providers/choice-and-process.md#agent-items).

### A profile's model list

Moved to [The operator's choice and process ownership](ai-providers/choice-and-process.md#a-profiles-model-list).

### What leaves the machine

Moved to [The operator's choice and process ownership](ai-providers/choice-and-process.md#what-leaves-the-machine).

## Process ownership and budgets

Moved to [The operator's choice and process ownership](ai-providers/choice-and-process.md#process-ownership-and-budgets).

## Usage capability declarations

Moved to [Usage: declarations, limits, history and Hide AI's own count](ai-providers/usage.md#usage-capability-declarations).

## Usage limits

Moved to [Usage: declarations, limits, history and Hide AI's own count](ai-providers/usage.md#usage-limits).

## Local historical usage readers

Moved to [Usage: declarations, limits, history and Hide AI's own count](ai-providers/usage.md#local-historical-usage-readers).

### Historical cost estimates

Moved to [Usage: declarations, limits, history and Hide AI's own count](ai-providers/usage.md#historical-cost-estimates).

## Counting Hide AI's own usage

Moved to [Usage: declarations, limits, history and Hide AI's own count](ai-providers/usage.md#counting-hide-ais-own-usage).

## Where the tokens go

Moved to [Usage: declarations, limits, history and Hide AI's own count](ai-providers/usage.md#where-the-tokens-go).

## Selection and fallback

Moved to [Selection, fallback, retries, logging and known gaps](ai-providers/selection-and-gaps.md#selection-and-fallback).

## The usage limit

Moved to [Selection, fallback, retries, logging and known gaps](ai-providers/selection-and-gaps.md#the-usage-limit).

## Retry policy

Moved to [Selection, fallback, retries, logging and known gaps](ai-providers/selection-and-gaps.md#retry-policy).

## Logging

Moved to [Selection, fallback, retries, logging and known gaps](ai-providers/selection-and-gaps.md#logging).

## Known gaps

Moved to [Selection, fallback, retries, logging and known gaps](ai-providers/selection-and-gaps.md#known-gaps).
