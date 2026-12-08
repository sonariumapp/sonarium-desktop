---
trigger: always_on
---

# Never Publish Without Explicit User Confirmation

- **Do not publish anything on your own.** Never run `git push`, create or move git tags, run `gh release create` / `gh release upload` / `gh release edit`, open or update GitHub PRs, trigger release workflows, or publish packages/plugins unless the user explicitly asks you to publish in that turn.
- Make and verify code changes **locally first**, show the user what changed and how it was verified, and wait for explicit approval before pushing or publishing.
