# ADR 0006: a review compares the project with itself as it was in the base

Date: 2026-12-27. Status: accepted.

## Context

`--diff` listed the files that the commits of a branch changed. For reviewing a pull request, or
code that was just generated, the owner asked for more: what is not committed, what the change does
to the structure, where to start, what was already read and what the pull request says.

## Decision

1. The comparison goes from where the branch left the base **to the disk**, with what is not
   committed and the files git does not know.
2. The imports of the base are built again in memory, with the changed files read from git
   (`cat-file`). Nothing is checked out, and nothing is written. New imports, cycles, links between
   modules, broken rules and libraries are the difference between the two graphs.
3. What was read is kept in the settings folder of the user, with a stamp of the content: a file
   that changes again is no longer marked.
4. A pull request is read with `gh`, the program of GitHub, only with `--pr` or in the list of the
   git dialog. It is the one exception to what [product](../product.md) keeps out of the git
   integration: it uses the network and an account.
5. A pull request chosen in that list is checked out **in a copy**, in the cache folder of the user,
   and reviewed there. The project stays on its branch, with what is not committed. It is the only
   place where git writes. There is one copy for each project: it borrows the objects, so it costs
   the size of the files, and the next pull request reuses it.
6. No bugs are looked for. That needs to run the tools of the project, which writes to it, or an AI,
   which sends the code away.

7. A pull request can be **approved, commented, refused or merged**, asked for by the owner on
   2026-12-27. It is the only thing the program changes outside of the machine, and:
   - only from the review, and only after a confirmation; a merge asks for the number of the pull
     request;
   - only what was read: the files on the disk must be at the last commit of the pull request, the
     review is recorded on that commit and the merge is refused if there is another one;
   - the repository is the one of the address of the pull request, so that nothing of the local
     clone changes. No rule of the branch is skipped (`--admin`) and no branch is deleted.

8. To keep up with code written in volume ([guide](../reviewing-ai-code.md)), asked for by the
   owner on 2026-12-27:
   - what was read is kept by **stretch of change**, a stamp of the lines it adds and removes,
     instead of point 3's stamp of the file;
   - the files are listed **by risk**, the order of reading being one key away;
   - clues are told by the text, and who names a declaration by its name. Neither is a verdict, and
     no AI is used;
   - coverage comes from a report that the project wrote; the program runs no test;
   - the trend unpacks old commits (`git archive`) into the cache folder and removes them.

## Consequences

- Two equal stretches in one file share the mark. Lines that only moved inside a stretch do not
  take it away.
- Who names a declaration may be too many for a common name, and misses what reaches it under
  another one.
- The base is linked with the manifests of **now**: a package renamed by the change may show imports
  as new.
- Without a test and copied code are told by the text: a test that reaches a file through another
  one does not count, and lists of fields may look like copies.

![The review of a pull request](../assets/screens/pr.png)
