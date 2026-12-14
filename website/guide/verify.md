---
editLink: true
---

# Sandbox

`cog verify` checks an arbitrary input string against the conventional commit specification.
It will not create any commit.

**Example:**

```bash
❯ cog verify "Your Mother Was A Hamster, And Your Father Smelt Of Elderberries"
Error: Invalid commit message
	Error: Missing commit type separator `:`

	1 | Your Mother Was A Hamster, And Your Father Smelt Of Elderberries
	  |     ^

	Expected format: <type>[(<scope>)][!]: <description>
	Allowed types: build, chore, ci, docs, feat, fix, perf, refactor, revert, style, test
```

Error messages take your `cog.toml` into account: the allowed commit types include your custom
[`commit_types`](../reference/config.md#commit-types), the allowed [`scopes`](../reference/config.md#scopes) are listed
when a scope is rejected, and a fix is suggested when the intent is clear:

```bash
❯ cog verify "feature: add lightcycle battles"
Error: Invalid commit message
	Commit message: 'feature: add lightcycle battles'
	Error: Commit type `feature` not allowed
	Allowed types: build, chore, ci, docs, feat, fix, perf, refactor, revert, style, test
	Did you mean `feat`?
	To allow `feature`, declare it under [commit_types] in cog.toml
```

## Reading from a file

You can also verify a commit message from a file:

```bash
❯ cog verify --file commit_message.txt
```

## Reading from stdin

To read from stdin, use `-` as the file argument:

```bash
❯ echo "feat(grid): Add lightcycle battles to the grid" | cog verify --file -
Add lightcycle battles to the grid (not committed) - now
	Author: Kevin Flynn
	Type: feat
	Scope: grid
```

This is particularly useful in CI/CD pipelines or when integrating with other tools:

```bash
❯ git log -1 --pretty=%B | cog verify --file -
```
