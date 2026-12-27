# Reviewing code written by AI

What the research and the guides agree on, and where each point is in telescope-rs. Looked up on
2026-12-27. Much of it comes from vendors and preprints: take the numbers as a direction.

## The practices

![Files to read, the riskiest first](assets/screens/review.png)

![Alerts, and the questions for a person](assets/screens/review-alerts.png)

![Approving says what was not read](assets/screens/pr-approve.png)

| Practice | Where it is in the review |
|----------|---------------------------|
| **A person approves**, and whoever submits understands what they submit | Approving asks for confirmation and says what was not read; the last question |
| **Intent before the diff**: what was asked, then whether that was done | The description of the pull request is the first row; the first question |
| **Small sittings**: up to 200–400 lines, under an hour, slower than 500 lines an hour | New lines and sittings at the top; marks by stretch, to stop and go on |
| **Effort by risk**: access, money, data, delivery first | Files by risk, with the reasons; `sensitive` words of the project |
| **Read the tests as closely as the code**: a passing suite may have been weakened | Skipped tests, removed test files, fewer assertions; "would the tests fail?" |
| **Watch for silenced checks**: suppressions, dropped errors, things left undone | Clues in the new lines |
| **Check new dependencies**: assistants invent package names that others then register | A clue on each new one: does it exist, is it the one meant? |
| **No secrets in code** | A clue |
| **Look for repeated code**, more common in what is generated | New code that is also elsewhere; the trend |
| **Clean looks are not correctness** | The questions on input, concurrency and permissions |
| **Automate what a tool can find**, keep people for design and intent | `check --base` in the CI; generated, formatting and moved files folded away |
| **Look at design first**: does it belong here, is it simpler than this? | New cycles and links between modules; the second question |

## What the tool does not do

It does not say whether the code is right. It runs nothing: no test, no analyzer, no mutation
testing, and it asks no registry whether a package exists. Those belong to the CI of the project.
Keeping the tests out of reach of the assistant that writes the code, with `CODEOWNERS` for
example, is also a choice of the repository.

## Sources

- [Google, what to look for in a code review](https://google.github.io/eng-practices/review/reviewer/looking-for.html),
  [small changes](https://google.github.io/eng-practices/review/developer/small-cls.html) and
  [the standard](https://google.github.io/eng-practices/review/reviewer/standard.html)
- [SmartBear, best practices for peer code review](https://smartbear.com/learn/code-review/best-practices-for-peer-code-review/),
  from the study at Cisco
- [How humans review AI-generated pull requests](https://arxiv.org/html/2605.02273v1) and
  [security-related AI pull requests](https://arxiv.org/html/2604.19965v1)
- [Review the checks instead of code](https://arxiv.org/pdf/2612.01434)
- [Slopsquatting](https://en.wikipedia.org/wiki/Slopsquatting)
- [Aviator, reviewing AI-generated pull requests](https://www.aviator.co/blog/how-to-review-ai-generated-pull-requests-at-scale-best-practices-for-2026/)
