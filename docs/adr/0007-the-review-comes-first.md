# ADR 0007: the review comes first, and an alert has to earn its place

Date: 2026-12-28. Status: accepted.

## Context

The program opened on the map, and the review was behind `--diff` and `d`. What few other tools do
is to say **what to read with care before approving code written by an assistant**, so the owner
decided that this is what the program is for, and that the map is its context.

The clues were also too many. On ten real changes of a large C# project, the version 0.1.0 told 45
new public declarations that nothing names and 36 copies. Most were tests, constructors, designer
files and `using` lines. Whoever sees one wrong alert in two stops reading them.

## Decision

1. `tscope` on a folder with changes **opens the review**. It compares with the default branch or,
   on that branch, with the last commit. Without changes it opens the map, as before. `Esc` leaves
   the review for the map.
2. The first tab, **Summary**, answers on one screen: what may go wrong, what to read and in which
   order, and what can be skipped. It takes the place of `Alerts`. It is `core::review::brief`, the same for every output.
3. An alert says **what, where and why it matters**. It is *serious* or *to look at*.
4. An alert is only told with evidence in the code. When in doubt, it is not: a missed clue costs
   less than the habit of ignoring all of them. So:
   - tests are compared one by one, by name, and one that moved is not one that is gone;
   - who was left behind by a changed signature is told by the **calls that fitted the old one and
     fit no declaration of now**, and not by who says the name;
   - a copy is told when it is a whole function, outside of tests;
   - what is inside of texts and comments is not code;
   - a handler that is empty but says why in a comment is a decision, not an oversight;
   - generated files (`*Designer.cs` among them) are never told, on either side of a comparison.
5. `tscope review` prints the same without a screen: text, Markdown for a comment on a pull request,
   annotations of GitHub, or JSON. It only fails when asked to, with `--fail-on`.
6. No AI and no network, as in [ADR 0006](0006-reviewing-a-change.md).

## Consequences

- An alert that is removed for being noisy may have been right once. [Measuring](../measuring.md)
  says how to find out, and an alert that is wrong in more than one in four goes away.
- The other tabs keep what is only information, such as who names a declaration.
