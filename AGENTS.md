# Working in Kugi

**Design unproven. No pull requests.** Keep feature branches local until
Dustin explicitly says the design is proven.

## Scope

Work one step at a time. Finish and verify the step Dustin asked for,
commit it, then stop. A discussion, example or spec is not permission to
start the next step.

## SOLID principles

Apply SOLID throughout the repository when designing, implementing and
reviewing changes.

- **Single responsibility** — Give each module one reason to change.
  Define each rule in one place.
- **Open/closed** — Where behavior varies, make it possible to add a new
  implementation without rewriting existing callers.
- **Liskov substitution** — Every implementation must honor the contract
  its callers rely on, including error behavior.
- **Interface segregation** — Keep traits focused so callers depend only
  on the operations they use.
- **Dependency inversion** — Let high-level policy define the capabilities
  it needs. Have low-level adapters implement those contracts.

Use the simplest Rust design that meets the current need. Introduce
abstractions when they solve a concrete problem. Keep dependencies flowing
one way, user-facing settings configurable and each default in one place.

## Testing

Test as you go. Check each change while you make it, before you commit
it, and test it where the behavior lives.

Keep only the tests that must keep passing for the rest of development:
rules from the spec, error codes, contracts callers rely on and bugs
that were fixed. Delete checks that only proved a step worked. Test each
rule once, and skip code with nothing to get wrong.

## Commits

- Check the branch and working tree before starting. Preserve unrelated
  changes. Never commit directly to main or force-push.
- Commit as you go. Each commit should cover one change and explain why.
  Use conventional prefixes such as feat:, fix:, refactor:, docs:, test:,
  chore: or perf:. Omit AI credits and co-author trailers.
- For small edits like wording or agent notes, commit on dev and
  fast-forward main to match.
- For features, behavior changes and refactors, branch from dev. Use a
  short name like feat/config-reload or fix/startup-crash. Avoid tool
  names. Ask Dustin if the scope is unclear.
- Push only when Dustin asks.

## Merging while the design is unproven

When Dustin asks to merge a significant change, check for divergence
and unrelated work first. Verify the branch and review the changelog.
Merge into dev with git merge --no-ff and explain what changed and why
in the merge message. Fast-forward main to dev, then delete the merged
local branch. If asked to push, push main and dev only.

## Changelog

Create CHANGELOG.md with the first code change, not before. Follow Keep
a Changelog. Record user-visible changes under [Unreleased] in the same
commit. Use Added, Changed, Fixed and Removed as needed.
Revise an existing entry if the behavior has yet to ship. Leave released
sections alone. Agent notes and repository setup need no entry.
