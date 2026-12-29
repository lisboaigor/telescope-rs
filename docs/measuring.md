# Measuring

An alert that is wrong half of the time teaches to ignore all of them. This is how to find out
whether they are right, on real changes and not on the ones made up for the tests.

## How

1. Choose **ten changes by a rule**, before looking at them: the last ten merged with more than 50
   new lines, for example. Choosing the interesting ones measures nothing.
2. For each one, in a copy of the project: `git checkout <commit>` and `tscope review --base <commit>^ .`
3. Read the change **before** the alerts, and write down what you would say in the review.
4. Mark each alert:
   - **useful**: you would look at it, ask or change something because of it;
   - **false**: it is wrong, or right and not worth the look.
5. **Missed**: what you wrote in step 3 that a tool could have told and did not. Write what it was.

| Change | New lines | Useful | False | Missed | What was missed |
| ------ | --------- | ------ | ----- | ------ | --------------- |
|        |           |        |       |        |                 |

An alert passes with **three useful in four**. One that does not is fixed or removed. When it was
adjusted by looking at some changes, it is measured again **on others**.

## Results

### 2026-12-28, by the assistant that wrote it

On a private C# project of 17 thousand files: the last changes with 3 or more C# files and 50 to 2,500 new
lines, in three groups of ten. The judgment is of who wrote the alerts and does not know the project,
so it **does not replace** that of the people below.

| Group | What version 0.1.0 listed | Alerts now | Useful | False |
| ----- | ------------------------- | ---------- | ------ | ----- |
| A, used to adjust them | 90 | 6 | not judged | not judged |
| B, the first evaluation | 309 | 6 | 2 | 4 |
| C, evaluated after fixing what B showed | 70 | 8 | 8 | 0 |

- What 0.1.0 listed are its clues, the public declarations that nothing named, the copies and the cycles.
- B failed, with one useful in three. An attribute that starts with `Ignore`, fakes in a project of tests
  and two cycles of classes in one module were told. After the fixes it has 2 alerts, both useful.
- Seven of the eight of C are copies between two projects, in only two changes: it is a narrow sample.
- Of 12 mistakes planted in the same project (handlers emptied, bodies not written, parameters added,
  functions copied), 12 were told after two fixes. Planted again later, 11 were: the class of the
  other one exists twice, in two projects, and the copy still takes the old call. In doubt, it is not told.
- These changes had almost no tests: the alerts about tests are only checked by the tests of this
  repository.
- What a person would have found and the alerts missed **was not measured**: it takes someone who knows
  the project.

### Five people

Still to be done. Whoever wants to do it: follow [How](#how) on your own project and open an issue with
the table, and with which parts of the program you opened. No code, please, only the counts.
