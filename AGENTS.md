# Working in Kugi

- [x] Initial release

## Releases

A release is a git tag on main, like v0.1.1, and both crates published to
crates.io from that commit: kugi first, then kugi-cli. There are no GitHub
releases.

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
- Push small changes on dev directly, and a branch only to open its pull
  request. Otherwise push only when Dustin asks. Push main, dev and the
  branch a pull request needs, nothing else.

## Merging

A change is small if one plain sentence covers it, like "read files
directly instead of from a hardcoded path". Commit small changes straight
on dev, fast-forward main to dev and, with a remote, push them directly.

A change is larger if it builds something new, like "create a system
for reloading config", or is release work such as release checks. Put it
on a branch from dev. Use a short name like feat/config-reload or
fix/startup-crash. Avoid tool names. Ask Dustin if the scope is unclear.

- With a remote, push the branch, open a pull request into dev and merge
  it.
- Without a remote, merge into dev with git merge --no-ff.

Before merging, check for divergence and unrelated work, verify the
branch and review the changelog. The merge message explains what changed
and why. Then fast-forward main to dev and delete the merged branch.

Once the initial release box is checked, or Dustin says to use pull
requests from now on, Kugi is a live project. Open a pull request for
every change instead of merging directly.

## Changelog

Create CHANGELOG.md with the first code change, not before. Follow Keep
a Changelog. Record user-visible changes under [Unreleased] in the same
commit. Use Added, Changed, Fixed and Removed as needed.
Revise an existing entry if the behavior has yet to ship. Leave released
sections alone. Agent notes and repository setup need no entry.
