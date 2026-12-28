use anyhow::Result;
use assert_cmd::Command;
use chrono::Utc;
use cmd_lib::{run_cmd, run_fun};
use indoc::{formatdoc, indoc};
use itertools::Itertools;
use pretty_assertions::assert_eq;
use sealed_test::prelude::*;
use std::fs;
use std::path::PathBuf;

use cocogitto_settings::Settings;

use cocogitto_test_helpers::*;

use super::cog_bump_auto;

macro_rules! assert_doc_eq {
    ($changelog:expr, $doc:literal $($arg:tt)*) => {
        assert_eq!(
            $changelog.split('\n').map(|line| line.trim()).join("\n"),
            formatdoc!($doc $($arg)*).split('\n').map(|line| line.trim()).join("\n")
        )
    };
}

#[test]
fn get_changelog_range() -> Result<()> {
    // Act
    let changelog = Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("changelog")
        .arg("0.30.0..0.32.3")
        .arg("-t")
        .arg("default")
        // Assert
        .assert()
        .success();

    let changelog = changelog.get_output();
    let changelog = &changelog.stdout;
    let changelog = String::from_utf8_lossy(changelog.as_slice());

    assert_doc_eq!(
        changelog.as_ref(),
        "## 0.32.3 - 2020-09-30
        #### Bug Fixes
        - fix openssl missing in CD - (1c0d2e9) - *oknozor*
        #### Documentation
        - tag, conventional commit and license badges to readme - (da6f63d) - *oknozor*

        - - -

        ## 0.32.2 - 2020-09-30
        #### Bug Fixes
        - (**cd**) bump setup-rust-action to v1.3.3 - (5350b11) - *oknozor*
        #### Documentation
        - add corrections to README - (9a33516) - *oknozor*

        - - -

        ## 0.32.1 - 2020-09-30
        #### Features
        - move check edit to dedicated subcommand and fix rebase - (fc74207) - *oknozor*
        - remove config commit on init existing repo - (1028d0b) - *oknozor*
        #### Bug Fixes
        - (**cd**) fix ci cross build command bin args - (7f04a98) - *oknozor*
        #### Documentation
        - rewritte readme completely - (b223f7b) - *oknozor*
        #### Refactoring
        - change config name to cog.toml - (d4aa61b) - *oknozor*


        ",
    );
    Ok(())
}

#[sealed_test]
fn get_changelog_from_untagged_repo() -> Result<()> {
    // Arrange
    git_init()?;
    let init = git_commit("chore: init")?;
    let commit_two = git_commit("feat(taef): feature")?;
    let commit_three = git_commit("fix: bug fix")?;

    // Act
    let changelog = Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("changelog")
        // Assert
        .assert()
        .success();

    let changelog = changelog.get_output();
    let changelog = &changelog.stdout;
    let changelog = String::from_utf8_lossy(changelog.as_slice());

    assert_doc_eq!(
        changelog.as_ref(),
        "## Unreleased ({init}..{commit_three})
        #### Features
        - (**taef**) feature - ({commit_two}) - Tom
        #### Bug Fixes
        - bug fix - ({commit_three}) - Tom
        #### Miscellaneous Chores
        - init - ({init}) - Tom


        ",
        init = &init[0..7],
        commit_two = &commit_two[0..7],
        commit_three = &commit_three[0..7]
    );
    Ok(())
}

#[sealed_test]
fn get_changelog_from_tagged_repo() -> Result<()> {
    // Arrange
    git_init()?;
    let init = git_commit("chore: init")?;
    let commit_one = git_commit("feat(taef): feature")?;
    git_tag("1.0.0")?;
    let commit_two = git_commit("fix: bug fix")?;

    // Act
    let changelog = Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("changelog")
        // Assert
        .assert()
        .success();

    let changelog = changelog.get_output();
    let changelog = &changelog.stdout;
    let changelog = String::from_utf8_lossy(changelog.as_slice());
    let today = Utc::now().date_naive().to_string();

    assert_doc_eq!(
        changelog.as_ref(),
        "## Unreleased ({commit_two}..{commit_two})
        #### Bug Fixes
        - bug fix - ({commit_two}) - Tom

        - - -

        ## 1.0.0 - {today}
        #### Features
        - (**taef**) feature - ({commit_one}) - Tom
        #### Miscellaneous Chores
        - init - ({init}) - Tom


        ",
        init = &init[0..7],
        commit_one = &commit_one[0..7],
        commit_two = &commit_two[0..7],
        today = today
    );
    Ok(())
}

#[sealed_test]
fn get_changelog_at_tag() -> Result<()> {
    // Arrange
    git_init()?;
    let init = git_commit("chore: init")?;
    let commit_one = git_commit("feat(taef): feature")?;
    let commit_two = git_commit("feat: feature 2")?;
    git_tag("1.0.0")?;
    let _ = git_commit("fix: bug fix")?;

    // Act
    let changelog = Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("changelog")
        .arg("--at")
        .arg("1.0.0")
        // Assert
        .assert()
        .success();

    let changelog = changelog.get_output();
    let changelog = &changelog.stdout;
    let changelog = String::from_utf8_lossy(changelog.as_slice());
    let today = Utc::now().date_naive();

    assert_doc_eq!(
        changelog.as_ref(),
        "## 1.0.0 - {today}
        #### Features
        - (**taef**) feature - ({commit_one}) - Tom
        - feature 2 - ({commit_two}) - Tom
        #### Miscellaneous Chores
        - init - ({init}) - Tom


        ",
        today = today,
        init = &init[0..7],
        commit_one = &commit_one[0..7],
        commit_two = &commit_two[0..7]
    );
    Ok(())
}

#[sealed_test]
fn get_changelog_with_tag_prefix() -> Result<()> {
    // Arrange
    let settings = Settings {
        tag_prefix: Some("v".to_string()),
        ..Default::default()
    };

    let settings = toml::to_string(&settings);
    fs::write("cog.toml", settings?)?;

    git_init()?;
    let init = git_commit("chore: init")?;
    let commit_one = git_commit("feat: feature 1")?;
    git_tag("v1.0.0")?;
    let commit_two = git_commit("fix: bug fix 1")?;

    // Act
    let changelog = Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("changelog")
        // Assert
        .assert()
        .success();

    let changelog = changelog.get_output();
    let changelog = &changelog.stdout;
    let changelog = String::from_utf8_lossy(changelog.as_slice());
    let today = Utc::now().date_naive();

    assert_doc_eq!(
        changelog.as_ref(),
        "## Unreleased ({commit_two}..{commit_two})
        #### Bug Fixes
        - bug fix 1 - ({commit_two}) - Tom

        - - -

        ## v1.0.0 - {today}
        #### Features
        - feature 1 - ({commit_one}) - Tom
        #### Miscellaneous Chores
        - init - ({init}) - Tom


        ",
        today = today,
        init = &init[0..7],
        commit_one = &commit_one[0..7],
        commit_two = &commit_two[0..7]
    );

    Ok(())
}

#[sealed_test]
fn get_changelog_at_tag_prefix() -> Result<()> {
    // Arrange
    let settings = Settings {
        tag_prefix: Some("v".to_string()),
        ..Default::default()
    };

    let settings = toml::to_string(&settings);
    std::fs::write("cog.toml", settings?)?;

    git_init()?;
    git_commit("chore: init")?;
    let _ = git_commit("feat: start")?;
    git_tag("v1.0.0")?;
    let commit_two = git_commit("feat: feature 1")?;
    let commit_three = git_commit("fix: bug fix 1")?;
    let commit_four = git_commit("chore(version): v2.0.0")?;
    git_tag("v2.0.0")?;
    let _ = git_commit("feat: end")?;

    // Act
    let changelog = Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("changelog")
        .arg("--at")
        .arg("v2.0.0")
        // Assert
        .assert()
        .success();

    let changelog = changelog.get_output();
    let changelog = String::from_utf8_lossy(&changelog.stdout);
    let today = Utc::now().date_naive();

    assert_doc_eq!(
        changelog.as_ref(),
        "## v2.0.0 - {today}
        #### Features
        - feature 1 - ({commit_two}) - Tom
        #### Bug Fixes
        - bug fix 1 - ({commit_three}) - Tom
        #### Miscellaneous Chores
        - (**version**) v2.0.0 - ({commit_four}) - Tom


        ",
        today = today,
        commit_two = &commit_two[0..7],
        commit_three = &commit_three[0..7],
        commit_four = &commit_four[0..7]
    );
    Ok(())
}

#[sealed_test]
fn get_changelog_from_tag_to_tagged_head() -> Result<()> {
    // Arrange
    git_init()?;
    let init = git_commit("chore: init")?;
    let commit_one = git_commit("feat: start")?;
    let commit_two = git_commit("feat: feature 1")?;
    git_tag("1.0.0")?;
    let commit_three = git_commit("feat: feature 2")?;
    let commit_four = git_commit("fix: bug fix 1")?;
    let commit_five = git_commit("chore(version): 2.0.0")?;
    git_tag("2.0.0")?;

    // Act
    let changelog = Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("changelog")
        // Assert
        .assert()
        .success();

    let changelog = changelog.get_output();
    let changelog = String::from_utf8_lossy(&changelog.stdout);
    let today = Utc::now().date_naive();
    assert_doc_eq!(
        changelog.as_ref(),
        "## 2.0.0 - {today}
        #### Features
        - feature 2 - ({commit_three}) - Tom
        #### Bug Fixes
        - bug fix 1 - ({commit_four}) - Tom
        #### Miscellaneous Chores
        - (**version**) 2.0.0 - ({commit_five}) - Tom

        - - -

        ## 1.0.0 - {today}
        #### Features
        - feature 1 - ({commit_two}) - Tom
        - start - ({commit_one}) - Tom
        #### Miscellaneous Chores
        - init - ({init}) - Tom


        ",
        today = today,
        init = &init[0..7],
        commit_one = &commit_one[0..7],
        commit_two = &commit_two[0..7],
        commit_three = &commit_three[0..7],
        commit_four = &commit_four[0..7],
        commit_five = &commit_five[0..7],
    );

    Ok(())
}

#[sealed_test]
fn get_changelog_is_unaffected_by_disable_changelog() -> Result<()> {
    // Arrange
    git_init()?;

    let cog_toml = indoc!("disable_changelog = true");

    run_cmd!(echo $cog_toml > cog.toml;)?;
    let init = git_commit("chore: init")?;
    let commit_one = git_commit("feat: start")?;
    let commit_two = git_commit("feat: feature 1")?;
    git_tag("1.0.0")?;

    // Act
    let changelog = Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("changelog")
        // Assert
        .assert()
        .success();

    let changelog = changelog.get_output();
    let changelog = String::from_utf8_lossy(&changelog.stdout);
    let today = Utc::now().date_naive();

    assert_doc_eq!(
        changelog.as_ref(),
        "## 1.0.0 - {today}
        #### Features
        - feature 1 - ({commit_two}) - Tom
        - start - ({commit_one}) - Tom
        #### Miscellaneous Chores
        - init - ({init}) - Tom


        ",
        today = today,
        init = &init[0..7],
        commit_one = &commit_one[0..7],
        commit_two = &commit_two[0..7],
    );
    Ok(())
}

#[sealed_test]
fn get_changelog_with_custom_template() -> Result<()> {
    // Arrange
    let crate_dir = env!("CARGO_MANIFEST_DIR");
    let template = PathBuf::from(crate_dir).join("tests/cog_tests/template.md");

    git_init()?;

    let cog_toml = indoc!(
        "[changelog]
        remote = \"github.com\"
        repository = \"test\"
        owner = \"test\""
    );

    run_cmd!(echo $cog_toml > cog.toml;)?;
    let init = git_commit("chore: init")?;
    let commit_one = git_commit("feat(scope1): start")?;
    let commit_two = git_commit("feat: feature 1")?;
    git_tag("1.0.0")?;
    let commit_three = git_commit("feat: feature 2")?;
    let commit_four = git_commit("fix: bug fix 1")?;
    let commit_five = git_commit("chore(version): 2.0.0")?;
    git_tag("2.0.0")?;

    // Act
    let changelog = Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("changelog")
        .arg("-t")
        .arg(template)
        // Assert
        .assert()
        .success();

    let changelog = changelog.get_output();
    let changelog = String::from_utf8_lossy(&changelog.stdout);
    let today = Utc::now().date_naive();

    assert_doc_eq!(
        changelog.as_ref(),
        "## [2.0.0](https://github.com/test/test/compare/1.0.0..2.0.0) - {today}
        #### Bug Fixes
        -  bug fix 1 - ([{commit_four_short}](https://github.com/test/test/commit/{commit_four})) - Tom
        #### Features
        -  feature 2 - ([{commit_three_short}](https://github.com/test/test/commit/{commit_three})) - Tom
        #### Miscellaneous Chores
        - **(version)** 2.0.0 - ([{commit_five_short}](https://github.com/test/test/commit/{commit_five})) - Tom

        - - -

        ## [1.0.0](https://github.com/test/test/compare/{init}..1.0.0) - {today}
        #### Features
        -  feature 1 - ([{commit_two_short}](https://github.com/test/test/commit/{commit_two})) - Tom
        - **(scope1)** start - ([{commit_one_short}](https://github.com/test/test/commit/{commit_one})) - Tom
        #### Miscellaneous Chores
        -  init - ([{init_commit}](https://github.com/test/test/commit/{init})) - Tom


        ",
        today = today,
        init = &init,
        init_commit = &init[0..7],
        commit_one = &commit_one,
        commit_one_short = &commit_one[0..7],
        commit_two = &commit_two,
        commit_two_short = &commit_two[0..7],
        commit_three = &commit_three,
        commit_three_short = &commit_three[0..7],
        commit_four = &commit_four,
        commit_four_short = &commit_four[0..7],
        commit_five = &commit_five,
        commit_five_short = &commit_five[0..7],
    );
    Ok(())
}

#[sealed_test]
fn should_ignore_merge_commit() -> Result<()> {
    // Arrange
    git_init()?;

    run_cmd!(git config merge.ff false;)?;
    run_cmd!(echo "ignore_merge_commits = true" > cog.toml;)?;
    git_commit("chore: init")?;
    git_commit("feat: first commit")?;
    run_cmd!(git checkout -b branch1;)?;
    git_commit("fix: fon branch 2")?;
    run_cmd!(
        git checkout master;
        git merge branch1;
    )?;

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("changelog")
        // Assert
        .assert()
        .success();

    Ok(())
}

#[sealed_test]
fn should_not_ignore_fixup_commit() -> Result<()> {
    // Arrange
    git_init()?;
    run_cmd!(echo "ignore_fixup_commits = false" > cog.toml;)?;
    git_commit("chore: init")?;
    let sha = git_commit("feat: first commit")?;
    run_cmd!(git checkout -b branch1;)?;
    git_commit("fix: fon branch 2")?;
    run_cmd!(
        echo toto > titi;
        git add .;
        git commit --fixup $sha;
    )?;

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("changelog")
        // Assert
        .assert()
        .success()
        .stderr(predicates::str::contains("1 | fixup! feat: first commit"));

    Ok(())
}

#[sealed_test]
fn should_ignore_fixup_commit() -> Result<()> {
    // Arrange
    git_init()?;
    git_commit("chore: init")?;
    let sha = git_commit("feat: first commit")?;
    run_cmd!(git checkout -b branch1;)?;
    git_commit("fix: fon branch 2")?;
    run_cmd!(
        echo toto > titi;
        git add .;
        git commit --fixup $sha;
    )?;

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("changelog")
        // Assert
        .assert()
        .success();

    Ok(())
}

#[sealed_test]
/// Test that the `omit_from_changelog` configuration
/// directive is honored if/when it is specified for
/// a given commit type.
fn ensure_omit_from_changelog_is_honored() -> Result<()> {
    // Arrange
    git_init()?;

    let cog_toml = indoc!(
        "[changelog]
        remote = \"github.com\"
        repository = \"test\"
        owner = \"test\"

        [commit_types]
        wip = { changelog_title = \"Work In Progress\", omit_from_changelog = false }"
    );

    let _setup = (
        run_cmd!(echo $cog_toml > cog.toml;)?,
        fs::read_to_string("cog.toml")?,
        git_commit("chore: init")?,
        git_commit("wip(some-scope): getting there")?,
        git_tag("1.0.0")?,
    );

    let changelog = Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("changelog")
        // Assert
        .assert()
        .success();

    let changelog = changelog.get_output();
    let changelog = String::from_utf8_lossy(&changelog.stdout);

    assert!(
        changelog.as_ref().contains("#### Work In Progress"),
        "Expected changelog to contain a \"Work In Progress\" entry but got:\n\n{}",
        changelog.as_ref()
    );

    let cog_toml = cog_toml.replace("omit_from_changelog = false", "omit_from_changelog = true");

    run_cmd!(echo $cog_toml > cog.toml;)?;

    let changelog = Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("changelog")
        // Assert
        .assert()
        .success();

    let changelog = changelog.get_output();
    let changelog = String::from_utf8_lossy(&changelog.stdout);

    assert!(
        !changelog.as_ref().contains("#### Work In Progress"),
        "Expected \"Work In Progress\" entry to be omitted from changelog but got:\n\n{}",
        changelog.as_ref()
    );

    Ok(())
}

#[sealed_test]
fn should_get_global_changelog() -> anyhow::Result<()> {
    // Arrange
    git_init()?;
    mkdir(&["packages/pkg1", "packages/pkg1"])?;

    let cog = indoc!(
        r#"[changelog]
        remote = "github.com"
        repository = "test"
        owner = "test"

        [monorepo.packages]
        pkg1 = { path = "packages/pkg1" }
        pkg2 = { path = "packages/pkg2" }
        "#
    );
    git_add(cog, "cog.toml")?;
    git_commit("chore: init")?;
    git_add("pkg1", "packages/pkg1/README.md")?;
    let _ = git_commit("feat: package 1 feat")?;
    git_add("pkg2", "packages/pkg2/README.md")?;
    let _ = git_commit("feat: package 2 fix")?;

    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("changelog")
        .arg("--template")
        .arg("monorepo_default")
        .assert()
        .success();

    Ok(())
}

/// Test that the `order` configuration
/// directive is honored if/when it is specified for
/// a given commit type and used in a sort.
#[sealed_test]
fn order_from_changelog() -> Result<()> {
    // Arrange
    git_init()?;

    let cog_toml = indoc!(
        "[changelog]
        remote = \"github.com\"
        repository = \"test\"
        owner = \"test\"

        [commit_types]
        feat = { changelog_title = \"Features\", order = 1 }
        fix = { changelog_title = \"Bug Fixes\", order = 2 }
        chore = { changelog_title = \"Miscellaneous Chores\", order = 3 }"
    );

    let template = indoc!(
        "{% for order, ordered_commits in commits | sort(attribute=\"type_order\") | group_by(attribute=\"type_order\")-%}
        #### {{ ordered_commits[0].type }}
        {% for commit in ordered_commits -%}
        - {{ commit.summary }}
        {% endfor %}
        {% endfor -%}"
    );

    let _setup = (
        run_cmd!(echo $cog_toml > cog.toml;)?,
        fs::read_to_string("cog.toml")?,
        run_cmd!(echo $template > template.md;)?,
        fs::read_to_string("template.md")?,
        git_commit("chore: init")?,
        git_commit("feat(scope1): start")?,
        git_commit("feat: feature 1")?,
        git_commit("feat: feature 2")?,
        git_commit("fix: bug fix 1")?,
    );

    let changelog = Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("changelog")
        .arg("-t")
        .arg("template.md")
        // Assert
        .assert()
        .success();

    let changelog = changelog.get_output();
    let changelog = String::from_utf8_lossy(&changelog.stdout);

    assert_eq!(
        changelog.as_ref(),
        formatdoc!(
            "#### Features
            - feature 2
            - feature 1
            - start

            #### Bug Fixes
            - bug fix 1

            #### Miscellaneous Chores
            - init



            "
        )
    );

    let cog_toml = cog_toml.replace("order = 1", "order = 5");

    run_cmd!(echo $cog_toml > cog.toml;)?;

    let changelog = Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("changelog")
        .arg("-t")
        .arg("template.md")
        // Assert
        .assert()
        .success();

    let changelog = changelog.get_output();
    let changelog = String::from_utf8_lossy(&changelog.stdout);

    assert_eq!(
        changelog.as_ref(),
        formatdoc!(
            "#### Bug Fixes
            - bug fix 1

            #### Miscellaneous Chores
            - init

            #### Features
            - feature 2
            - feature 1
            - start



            "
        )
    );

    Ok(())
}

#[sealed_test]
/// Test that the `order` configuration
/// directive is honored if/when it is specified for
/// a given commit type and used in a sort.
fn group_by_type() -> Result<()> {
    // Arrange
    git_init()?;

    let cog_toml = indoc!(
        "[changelog]
        remote = \"github.com\"
        repository = \"test\"
        owner = \"test\"

        [commit_types]
        feat = { changelog_title = \"Features\", order = 1 }
        fix = { changelog_title = \"Bug Fixes\", order = 2 }
        chore = { changelog_title = \"Miscellaneous Chores\", order = 3 }"
    );

    let template = indoc!(
        "{% for value in commits | group_by_type -%}
        #### {{ value.0 }}
        {% for commit in value.1 -%}
        - {{ commit.summary }}
        {% endfor %}
        {% endfor -%}"
    );

    let _setup = (
        run_cmd!(echo $cog_toml > cog.toml;)?,
        fs::read_to_string("cog.toml")?,
        run_cmd!(echo $template > template.md;)?,
        fs::read_to_string("template.md")?,
        git_commit("chore: init")?,
        git_commit("feat(scope1): start")?,
        git_commit("feat: feature 1")?,
        git_commit("feat: feature 2")?,
        git_commit("fix: bug fix 1")?,
    );

    let changelog = Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("changelog")
        .arg("-t")
        .arg("template.md")
        // Assert
        .assert()
        .success();

    let changelog = changelog.get_output();
    let changelog = String::from_utf8_lossy(&changelog.stdout);

    assert_eq!(
        changelog.as_ref(),
        formatdoc!(
            "#### Features
            - feature 2
            - feature 1
            - start

            #### Bug Fixes
            - bug fix 1

            #### Miscellaneous Chores
            - init



            "
        )
    );

    let cog_toml = cog_toml.replace("order = 1", "order = 5");

    run_cmd!(echo $cog_toml > cog.toml;)?;

    let changelog = Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("changelog")
        .arg("-t")
        .arg("template.md")
        // Assert
        .assert()
        .success();

    let changelog = changelog.get_output();
    let changelog = String::from_utf8_lossy(&changelog.stdout);

    assert_eq!(
        changelog.as_ref(),
        formatdoc!(
            "#### Bug Fixes
            - bug fix 1

            #### Miscellaneous Chores
            - init

            #### Features
            - feature 2
            - feature 1
            - start



            "
        )
    );

    Ok(())
}

#[sealed_test]
fn changelog_from_commit_range_should_be_the_same_as_changelog_from_tag_range() -> Result<()> {
    // Arrange
    git_init()?;

    git_commit("feat: feature 1")?;
    let sha_0_1 = git_commit("feat: feature 2")?;
    let _ = git_tag("0.1.0");
    git_commit("feat: feature 3")?;

    Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("bump")
        .arg("--auto")
        .assert()
        .success();

    let sha_0_2 = run_fun!(git log --format=%H -n 1)?;

    // Act
    let changelog_from_commit_range = Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("changelog")
        .arg(&format!("{sha_0_1}..{sha_0_2}"))
        .assert()
        .success();

    let changelog_from_commit_range =
        String::from_utf8_lossy(&changelog_from_commit_range.get_output().stdout);

    let changelog_from_tag_range = Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("changelog")
        .arg(&"0.1.0..0.2.0".to_string())
        .assert()
        .success();

    let changelog_from_tag_range =
        String::from_utf8_lossy(&changelog_from_tag_range.get_output().stdout);

    // Assert
    pretty_assertions::assert_eq!(changelog_from_commit_range, changelog_from_tag_range);

    Ok(())
}

#[sealed_test]
fn chore_commit_with_breaking_change_should_be_displayed_in_changelog() -> Result<()> {
    // Arrange
    git_init()?;
    let cog_toml = indoc!(
        "[commit_types]
        chore = { omit_from_changelog = true }"
    );
    git_add(cog_toml, "cog.toml")?;
    let _ = git_commit("chore: init")?;
    let commit_one = git_commit("feat: feature")?;
    git_tag("1.0.0")?;
    let commit_two = git_commit("chore!: breaking change in chore")?;

    // Act
    let changelog = Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("changelog")
        // Assert
        .assert()
        .success();

    let changelog = changelog.get_output();
    let changelog = &changelog.stdout;
    let changelog = String::from_utf8_lossy(changelog.as_slice());
    let today = Utc::now().date_naive().to_string();

    assert_doc_eq!(
        changelog.as_ref(),
        r#"## Unreleased ({commit_two}..{commit_two})
        #### Miscellaneous Chores
        - <span style="background-color: #d73a49; color: white; padding: 2px 6px; border-radius: 3px; font-weight: bold; font-size: 0.85em;">BREAKING</span>breaking change in chore - ({commit_two}) - Tom

        - - -

        ## 1.0.0 - {today}
        #### Features
        - feature - ({commit_one}) - Tom


        "#,
        commit_one = &commit_one[0..7],
        commit_two = &commit_two[0..7],
        today = today
    );
    Ok(())
}

#[sealed_test]
fn changelog_monorepo_multi_versions() -> Result<()> {
    // Arrange
    git_init()?;
    let today = Utc::now().date_naive();
    run_cmd!(mkdir -p zz)?;

    let cog = indoc!(
        r#"
        tag_prefix = "v"

        [monorepo.packages]
        zz = { path = "zz" }
        "#
    );

    git_add(cog, "cog.toml")?;
    let sha_1 = git_commit_short("chore: init")?;
    git_add("", "zz/lib.rs")?;
    git_add("", "main.rs")?;
    let sha_2 = git_commit_short("feat: add implementation")?;

    let sha_3 = cog_bump_auto()?;

    git_add(".", "zz/lib.rs")?;
    git_add(".", "main.rs")?;
    let sha_4 = git_commit_short("fix: combat nasty bug")?;

    let sha_5 = cog_bump_auto()?;

    // Act
    let result = Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("changelog")
        // ignore package bumps until they are fixed
        .arg("-t")
        .arg("default")
        // Assert
        .assert()
        .success();

    let changelog = result.get_output();
    let changelog = &changelog.stdout;
    let changelog = String::from_utf8_lossy(changelog.as_slice());

    assert_eq!(
        changelog,
        format!(
            "## v0.1.1 - {today}
#### Bug Fixes
- combat nasty bug - ({sha_4}) - Tom
#### Miscellaneous Chores
- (**version**) v0.1.1 - ({sha_5}) - Tom

- - -

## v0.1.0 - {today}
#### Features
- add implementation - ({sha_2}) - Tom
#### Miscellaneous Chores
- (**version**) v0.1.0 - ({sha_3}) - Tom
- init - ({sha_1}) - Tom


",
            today = today,
            sha_1 = sha_1,
            sha_2 = sha_2,
            sha_3 = sha_3,
            sha_4 = sha_4,
            sha_5 = sha_5,
        )
    );

    Ok(())
}

#[sealed_test]
fn unified_changelog() -> Result<()> {
    // Arrange
    git_init()?;
    let today = Utc::now().date_naive();
    let cog = indoc!(
        r#"
        [monorepo.packages]
        a = { path = "a" }
        b = { path = "b" }
        "#
    );
    git_add(cog, "cog.toml")?;
    let sha_1 = git_commit_short("chore: init")?;
    git_add(".", "a/feat")?;
    let sha_2 = git_commit_short("feat(a): implement a")?;
    git_add(".", "b/feat")?;
    let sha_3 = git_commit_short("feat(b): implement b")?;
    git_add(".", "a/fix")?;
    git_add(".", "b/fix")?;
    let sha_4 = git_commit_short("fix: everything")?;
    git_tag("1.0.0")?;
    git_tag("a-1.0.0")?;
    git_tag("b-1.0.0")?;

    // Act
    let result = Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("changelog")
        .arg("--unified")
        // Assert
        .assert()
        .success();

    let changelog = String::from_utf8_lossy(&result.get_output().stdout);

    assert_eq!(
        changelog,
        formatdoc! {
            r#"
            ## 1.0.0 - {today}
            ### Package updates
            - a bumped to a-1.0.0
            - b bumped to b-1.0.0
            ### All changes
            #### Features
            - (**a**) implement a - ({sha_2}) - Tom
            - (**b**) implement b - ({sha_3}) - Tom
            #### Bug Fixes
            - everything - ({sha_4}) - Tom
            #### Miscellaneous Chores
            - init - ({sha_1}) - Tom


            "#,
            today = today,
            sha_1 = sha_1,
            sha_2 = sha_2,
            sha_3 = sha_3,
            sha_4 = sha_4,
        }
    );

    Ok(())
}

#[sealed_test]
fn monorepo_changelog_default_template() -> Result<()> {
    // Arrange
    git_init()?;
    let today = Utc::now().date_naive();
    let cog = indoc!(
        r#"
        [monorepo.packages]
        pkg = { path = "pkg" }
        "#
    );
    git_add(cog, "cog.toml")?;
    let sha_1 = git_commit_short("chore: init")?;
    git_add(".", "pkg/feat")?;
    git_commit("feat(pkg): implement pkg")?;
    git_add(".", "global/fix")?;
    git_add(".", "pkg/fix")?;
    let sha_2 = git_commit_short("fix: everything")?;
    git_tag("0.1.0")?;
    git_tag("pkg-0.1.0")?;

    // Act
    let result = Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("changelog")
        // Assert
        .assert()
        .success();

    let changelog = String::from_utf8_lossy(&result.get_output().stdout);

    assert_eq!(
        changelog,
        formatdoc! {
            r#"
            ## 0.1.0 - {today}
            ### Package updates
            - pkg bumped to pkg-0.1.0
            ### Global changes
            #### Bug Fixes
            - everything - ({sha_2}) - Tom
            #### Miscellaneous Chores
            - init - ({sha_1}) - Tom


            "#,
            today = today,
            sha_1 = sha_1,
        }
    );

    Ok(())
}

#[sealed_test]
fn changelog_compare_link_starts_at_previous_tag() -> Result<()> {
    // Arrange
    let settings = indoc!(
        r#"
        tag_prefix = "v"
        [changelog]
        template = "remote"
        remote = "github.com"
        owner = "example"
        repository = "demo"
    "#
    );
    git_init()?;
    git_add(settings, "cog.toml")?;
    git_commit("chore: configure cog")?;
    git_commit("chore: init")?;
    git_commit("feat: first feature")?;
    Command::new(assert_cmd::cargo_bin!("cog"))
        .args(["bump", "--version", "0.1.0"])
        .assert()
        .success();
    git_commit("feat: second feature")?;
    git_commit("fix: a fix")?;

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .args(["bump", "--version", "0.2.0"])
        .assert()
        .success();

    // Assert
    let changelog = fs::read_to_string("CHANGELOG.md")?;
    let bumped = changelog
        .lines()
        .find(|line| line.starts_with("## [v0.2.0]"));
    assert!(
        bumped.is_some_and(|line| line.contains("compare/v0.1.0..v0.2.0")),
        "{bumped:?}"
    );

    let at_tag = Command::new(assert_cmd::cargo_bin!("cog"))
        .args(["changelog", "--at", "v0.2.0"])
        .assert()
        .success();
    let at_tag = String::from_utf8_lossy(&at_tag.get_output().stdout);
    let at_tag = at_tag.lines().find(|line| line.starts_with("## [v0.2.0]"));
    assert!(
        at_tag.is_some_and(|line| line.contains("compare/v0.1.0..v0.2.0")),
        "{at_tag:?}"
    );

    Ok(())
}

#[sealed_test]
fn first_release_links_to_its_tag() -> Result<()> {
    // Arrange
    let settings = indoc!(
        r#"
        tag_prefix = "v"
        [changelog]
        template = "remote"
        remote = "github.com"
        owner = "example"
        repository = "demo"
    "#
    );
    let today = Utc::now().date_naive();
    let heading = format!("## [v0.1.0](https://github.com/example/demo/tree/v0.1.0) - {today}");
    git_init()?;
    git_add(settings, "cog.toml")?;
    git_commit("chore: init")?;
    git_commit("feat: first feature")?;

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .args(["bump", "--version", "0.1.0"])
        .assert()
        .success();
    let bumped = fs::read_to_string("CHANGELOG.md")?;

    git_commit("feat: second feature")?;
    git_tag("v0.2.0")?;
    let full = cog_changelog(&[])?;
    let at_tag = cog_changelog(&["--at", "v0.1.0"])?;

    // Assert
    for changelog in [&bumped, &full, &at_tag] {
        assert!(changelog.contains(&heading), "{changelog}");
        assert!(changelog.contains("first feature"), "{changelog}");
    }
    assert!(
        full.contains("## [v0.2.0](https://github.com/example/demo/compare/v0.1.0..v0.2.0)"),
        "{full}"
    );

    Ok(())
}

#[sealed_test]
fn first_release_text_replaces_its_commits() -> Result<()> {
    // Arrange
    let settings = indoc!(
        r#"
        [changelog]
        first_release = "Initial release."
    "#
    );
    let today = Utc::now().date_naive();
    git_init()?;
    git_add(settings, "cog.toml")?;
    git_commit("chore: init")?;
    git_commit("feat: first feature")?;

    // Act
    Command::new(assert_cmd::cargo_bin!("cog"))
        .args(["bump", "--version", "0.1.0"])
        .assert()
        .success();
    let first_bump = fs::read_to_string("CHANGELOG.md")?;

    git_commit("feat: second feature")?;
    Command::new(assert_cmd::cargo_bin!("cog"))
        .args(["bump", "--version", "0.2.0"])
        .assert()
        .success();
    let second_bump = fs::read_to_string("CHANGELOG.md")?;
    let full = cog_changelog(&[])?;
    let at_tag = cog_changelog(&["--at", "0.1.0"])?;

    // Assert
    let first = format!("## 0.1.0 - {today}\n\nInitial release.\n\n");
    for changelog in [&first_bump, &second_bump, &full] {
        assert!(changelog.contains(&first), "{changelog}");
        assert!(!changelog.contains("first feature"), "{changelog}");
    }
    for changelog in [&second_bump, &full] {
        assert!(changelog.contains("second feature"), "{changelog}");
    }
    assert_eq!(at_tag.trim_end(), first.trim_end());

    Ok(())
}

#[sealed_test]
fn first_release_text_is_not_used_before_a_release() -> Result<()> {
    // Arrange
    let settings = indoc!(
        r#"
        [changelog]
        first_release = "Initial release."
    "#
    );
    git_init()?;
    git_add(settings, "cog.toml")?;
    git_commit("chore: init")?;
    git_commit("feat: first feature")?;

    // Act
    let changelog = cog_changelog(&[])?;

    // Assert
    assert!(changelog.contains("## Unreleased"), "{changelog}");
    assert!(changelog.contains("first feature"), "{changelog}");
    assert!(!changelog.contains("Initial release."), "{changelog}");

    Ok(())
}

#[sealed_test]
fn first_release_text_is_used_for_each_package() -> Result<()> {
    // Arrange
    let settings = indoc!(
        r#"
        [changelog]
        first_release = "Initial release."

        [monorepo.packages]
        one = { path = "one" }
        two = { path = "two" }
    "#
    );
    git_init()?;
    git_add(settings, "cog.toml")?;
    git_commit("chore: init")?;
    git_add("one", "one/file")?;
    git_commit("feat: feature in one")?;
    cog_bump_auto()?;
    git_add("two", "two/file")?;
    git_commit("feat: feature in two")?;
    git_add("one more", "one/file")?;
    git_commit("fix: fix in one")?;

    // Act
    cog_bump_auto()?;
    let global = fs::read_to_string("CHANGELOG.md")?;
    let one = fs::read_to_string("one/CHANGELOG.md")?;
    let two = fs::read_to_string("two/CHANGELOG.md")?;

    // Assert
    assert_eq!(global.matches("Initial release.").count(), 1, "{global}");
    assert_eq!(one.matches("Initial release.").count(), 1, "{one}");
    assert!(one.contains("fix in one"), "{one}");
    assert!(!one.contains("feature in one"), "{one}");
    assert_eq!(two.matches("Initial release.").count(), 1, "{two}");
    assert!(!two.contains("feature in two"), "{two}");

    Ok(())
}

fn cog_changelog(args: &[&str]) -> Result<String> {
    let changelog = Command::new(assert_cmd::cargo_bin!("cog"))
        .arg("changelog")
        .args(args)
        .assert()
        .success();

    Ok(String::from_utf8(changelog.get_output().stdout.clone())?)
}
