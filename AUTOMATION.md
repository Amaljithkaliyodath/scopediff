# Non-interactive verification examples

ScopeDiff compares the current project with a baseline created before the task. The baseline must be available in the same project at verification time; a fresh checkout alone does not contain it. ScopeDiff does not configure Git ignore rules. Add `.scopediff/` to your project's `.gitignore`, or add the same line to `.git/info/exclude` for a local-only rule. Check with `git check-ignore .scopediff/baseline.json`. Ignore rules do not protect files already tracked by Git; review tracked metadata separately. Captured baselines can contain confidential source content, so do not commit them.

For a local task, run `scopediff start --allow src/` before the task and `scopediff check` afterwards. Exit code 3 means out-of-scope changes; other nonzero codes indicate an operational or usage error. Keep the baseline until the task is verified, then remove it explicitly with `scopediff reset --yes`.

An optional pre-commit hook can invoke an already-created baseline:

```sh
#!/bin/sh
scopediff check
```

Install and manage the hook yourself; ScopeDiff does not modify Git configuration or install hooks. A hook cannot create a useful baseline after the changes it is meant to verify.

For a GitHub Actions job, start the baseline immediately before the automated task and check immediately afterwards in the same workspace:

```yaml
steps:
  - uses: actions/checkout@v4
  # Install a trusted ScopeDiff executable through your own approved process.
  - run: scopediff start --allow src/
  # Run the task to be checked here, in the same workspace.
  - run: scopediff check
```

If the task and check run in separate jobs, securely transfer the baseline as a private, access-controlled artifact and restore it to the same project root; baseline root validation and runner paths must match. Avoid `--capture-content` unless retaining source snapshots is explicitly acceptable. A nonzero `check` fails the workflow step, including exit code 3.
