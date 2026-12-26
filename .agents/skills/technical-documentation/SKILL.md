---
name: technical-documentation
description: Write and maintain the README, architecture, agent guide, skills and API documentation. Use when behaviour, interfaces, commands or phase status change.
---

# Technical documentation

## 1. Skill name

`technical-documentation`

## 2. Description

Write and maintain the README, architecture, agent guide, skills and API documentation. Use when behaviour, interfaces, commands or phase status change.

## 3. Scope

In scope:

- Markdown files in the repository.
- Rust documentation comments.
- Skill files in `.agents/skills`.

Out of scope: marketing text and in-game text.

## 4. Required technical knowledge

- Markdown, Mermaid and rustdoc.
- The project's architecture and vocabulary.
- Plain, direct technical writing.

## 5. Workflow

1. Name the reader and what they need to do.
2. Check the facts in the code; do not rely on older text.
3. Write the shortest text that answers the question.
4. Run every command and follow every link.
5. Update other files that state the same fact.

## 6. Engineering standards

- Describe what exists, and mark planned work with its phase.
- Use one term for one thing across all files.
- State units, frames and limits next to the value.
- Use tables for reference data, steps for procedures and prose for reasons.
- Never publish a result that was not observed.

## 7. Testing requirements

- `cargo doc --workspace --no-deps` finishes without warnings.
- Commands work from a clean checkout.
- Relative links point to existing files.
- Every skill has all ten sections and valid front matter.

## 8. Common failure cases

| Symptom | Cause and fix |
| --- | --- |
| The README promises features that do not exist | Plans are written as facts. Add the phase or remove them. |
| Two files disagree | The fact is copied. Keep it in one place and link to it. |
| A command fails for a new contributor | A prerequisite is missing. Test in a clean environment. |
| Comments repeat the code | Explain the reason, unit or constraint instead. |

## 9. Integration rules

- Documentation changes ship with the code that they describe.
- Interface tables in `AGENTS.md` match the crates.
- Phase status changes in the README only when the exit criteria are met.

## 10. Quality checklist

- [ ] Commands and links were checked.
- [ ] Status statements are true today.
- [ ] Terms and units are consistent.
- [ ] The text has no filler.
