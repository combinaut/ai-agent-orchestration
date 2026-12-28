# How the architect chooses a model

The [architect](../skills/architect/SKILL.md) picks the tier for the task first. For normal implementation, investigation and routine review, eligible worker models are equally suited. The architect picks the family with the lowest weekly use unless a specific reason makes another family a better fit. Each dispatch note records the model, the reason and each enabled family’s weekly use at dispatch time.

For example, if Claude has used 60% and Codex has used 25%, Codex gets a task either can handle equally well. If Claude is a better fit, Claude gets the task.

## Choose the available models

Press **prefix+shift+s** in Herdr and open the **Models** page, or edit [settings](settings.md). Set `providers.enabled` to choose families and `providers.claude` to limit Claude tiers. The Coordinator and architects have separate model settings, both defaulting to `claude-opus-5-6`. For workers, choose from Claude, Codex, Gemini, Cursor and pi.

Setup suggests `gpt-6.2-sol` for Codex workers and `gpt-6.3-astra` for Codex smart workers. If setup detects a model from your Codex configuration, it prefills that model for routine work. Gemini uses `gemini-4-hydrogen-medium` for routine work and `gemini-4-neon-high` for hard work. Rerunning setup keeps your saved model choices.

| Task | Typical choice |
| --- | --- |
| A lookup or a well-defined, low-risk edit | Haiku if enabled |
| Implementation, investigation or routine review | A worker model from an eligible family |
| Ambiguous requirements, cross-system design or a costly failure risk | A smart model such as Opus |
| The hardest diagnosis or high-risk review | Fable if enabled |

The architect reassesses the tier as the work changes. A [worker](workers.md) finishes its current call and writes a handoff before a fresh session takes over on a different model.

If a provider refuses work because of quota, the architect reports the switch once and routes new work to another enabled family. With only one family enabled, it tries another allowed tier. Check [AI usage](usage.md) for reset times.

## Independent review

A fresh reviewer at least as strong as the author checks the change. The architect prefers a different family. Claude or Codex reviews Gemini’s pull requests.

Sensitive changes such as credentials, deployment and installer updates call for a stronger allowed tier, as does a HIGH finding from a Sonnet review. If no stronger tier is available, a fresh reviewer uses the strongest allowed tier.
