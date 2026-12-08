---
name: review-pr
argument-hint: '<MR-iid | MR-url> [--no-merge] [--dry-run] [--tier S|M|L|XL]'
description: "Review GitLab Merge Request for bugs, security, logic, and AGENTS.md/pack rules compliance. Sizes the MR first (tier S/M/L/XL). Posts comment and auto-merges if clean."
allowed-tools: Bash(glab mr *), Bash(glab api *), Bash(git diff*), Bash(git log*), Bash(git fetch*), Bash(git show*), Bash(git merge-base*), Bash(php -l *), Bash(bash ~/.omp/shared/vtiger/pack/skills/review-pr/scripts/*), mcp__pms_*, Agent, Read, Grep, Glob
---

# /review-pr — review a GitLab MR

`$ARGUMENTS` = `<MR-iid | MR-url> [--no-merge] [--dry-run] [--tier S|M|L|XL]`.

Read `skill://review-pr` and execute its workflow EXACTLY on `$ARGUMENTS`: pre-checks + PMS ticket → one parallel data pass (diff, `php-gate.sh`, `release-pick-preview.sh`, `ep-hits.sh`, `mr-profile.sh`) → decide the tier BEFORE reviewing (S = main reviews alone; M/L/XL = the subagent layout the skill names) → review → validate blockers → post comment with "Tier" and "Gate tự động" → auto-merge only if clean AND gate PASS/SKIP, unless `--no-merge`/`--dry-run`. Obey `~/.omp/agent/APPEND_SYSTEM.md`. Mechanical severity — no subjective downgrade.
