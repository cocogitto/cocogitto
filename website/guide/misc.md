---
editLink: true
---

## Make Cocogitto skip CI CD

The `--skip-ci` option of the `bump` and `commit` commands offers the possibility to skip CI/CD by adding a "skip-ci" string your commits. The default string used by Cocogitto is `[skip ci]` but you can override it with your own string:

- Using the `skip_ci` configuration in the `cog.toml`.
- Using the `--skip-ci-override` option of the `bump` and `commit` commands.

Note that the `--skip-ci-override` option has precedence over the `skip_ci` configuration in the `cog.toml`.

**Example:**

```bash
❯ cog bump --skip-ci
```

**Result:**

```bash
❯ git log
commit xxx (HEAD -> main, tag: 1.0.0)
Author: John Doe <jon.doe@unknown.com>
Date: Tue Mar 7 15:06:18 2023 +0200
    chore(version): 1.0.0 [skip ci]
```

**Example with `cog.toml` configuration:**

```toml
skip_ci = "[ci-skip]"
```

```bash
❯ cog bump --skip-ci
```

**Result:**

```bash
❯ git log
commit xxx (HEAD -> main, tag: 1.0.0)
Author: John Doe <jon.doe@unknown.com>
Date: Tue Mar 7 15:06:18 2023 +0200
    chore(version): 1.0.0 [ci-skip]
```

**Another example using the `--skip-ci-override` option:**

```bash
❯ cog bump --skip-ci-override "[ci-skip]"
```

**Result:**

```bash
❯ git log
commit xxx (HEAD -> main, tag: 1.0.0)
Author: John Doe <jon.doe@unknown.com>
Date: Tue Mar 7 15:06:18 2023 +0200
    chore(version): 1.0.0 [ci-skip]
```

## Skip untracked or uncommitted changes

By default, Cocogitto will abort bump if there are uncommitted or untracked changes. You can change this behavior using
the `skip_untracked` configuration in the `cog.toml` file or the `--skip-untracked` option of the `bump` command. If so,
the warning will be printed to `stderr` and the bump will continue.

## Disable bump commit creation

When bumping by default, Cocogitto will create a commit that will include the Changelog(s), the tag(s) and any file
updated in the `pre_bump_hooks`.

**Example with a monorepo**:

```bash
❯ git log
commit xxx (HEAD -> main, tag: 0.1.0, tag: one-0.1.0)
Author: John Doe <jon.doe@unknown.com>
Date: Tue Mar 7 15:06:18 2023 +0200
    chore(version): bump packages
```

To disable its creation, you can use the `disable_bump_commit` configuration in the `cog.toml` or
the `--disable-bump-commit` option of the `cog bump` command. In that case, Cocogitto will create the tag(s) on the
latest commit and will not commit the files mentioned above. They will have to be manually committed, for example using
the `post_bump_hooks`.

Changelog generation can be disabled the same way, with the `disable_changelog` configuration or the
`--disable-changelog` option of the `cog bump` command. Combined with `--disable-bump-commit`, `cog bump` only creates
the tag(s), for example to tag a release commit whose changelog was already prepared and merged in a pull request:

```bash
cog bump --auto --disable-bump-commit --disable-changelog
```

## Get the current version

It's sometime needed to display the current version for scripting purpose.
You can print the latest SemVer tag on your repo with the `get-version` subcommand:

```bash
❯ cog get-version
Current version:
5.3.1
```

To silence the additional info and get only the version use the `-v` flag (note that the flag is before `get-version`):

```bash
❯ cog -v get-version
5.3.1
```

If working on a monorepo you can also specify the target package:

```bash
❯ cog get-version --package gill-db
Current version:
0.1.0
```

If you need the command to print a version no matter the state of your repository, you can provide a fallback:

```bash
❯ cog get-version --fallback 0.1.0
Current version:
0.1.0
```

To include prerelease versions, use the `--include-prereleases` flag:

```bash
❯ cog get-version --include-prereleases
Current version:
0.2.0-alpha.1
```

To print the full tag name, use the `--tag` flag:

```bash
❯ cog get-version --tag
Current version:
v0.1.0
```

## Change path to config file

By default, cocogitto uses the `cog.toml` file at the root of a repo, or `.config/cog.toml` if there is no `cog.toml`.
Alternatively you can use `--config` to specify a path to the config file it should use, relative to the repository root.
This allows you to move your config file wherever you want and specify an absolute path to it.

For example to create a wrapper using Nix:

```sh
cocogitto --config /nix/store/...-cocogitto.toml $@
```

## Invalid config file

If the config file cannot be read, for instance because of a typo in a setting name or an invalid value,
every command except `cog init` stops with an error instead of ignoring your configuration:

```bash
❯ cog check
Error: Invalid config file `cog.toml`
	unknown field `descripton_case`
	Did you mean `description_case`?
```
