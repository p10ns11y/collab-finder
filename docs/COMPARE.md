# Compare with career-ops

kanithanj.ai is the public site for collab-finder.

This page compares it with [career-ops](https://github.com/career-ops-hq/career-ops) and with [Visualizer](https://github.com/p10ns11y/visualizer).

career-ops is an open project.

It helps a person prepare, apply and follow up.

Thank you to the career-ops maintainers for that open work.

The same page is on the public site at `/compare`.

## How to read a status

**In this app.** The behavior is in this project and the public site uses it.

**In progress.** Part of the work is in this repository. The public site does not finish it.

**Planned.** This repository does not have it yet.

## What collab-finder could borrow from career-ops

### Interview practice

Status: Planned

career-ops lets you practice and get feedback.

It keeps a story bank.

It keeps debriefs.

This project has no practice set, no story bank and no debrief.

### A check that blocks numbers missing from the CV

Status: Planned

career-ops blocks a number that is not in the CV.

This project does not block a number that is missing from the CV.

### Tracking after you apply

Status: In progress

career-ops times the follow-up.

It sorts replies.

It checks whether a score predicted the outcome.

This project can record an outcome.

It can check whether a past application was in the match list.

The public site does not track your applications.

It does not sort replies.

It does not show that a score predicted the result.

## What career-ops could borrow from collab-finder and Visualizer

career-ops asks an SI model for a score from 1 to 5.

It does not show a formula.

It runs inside one coding command-line tool.

It prints text in a terminal.

### Fixed weights and three groups

Status: In this app

The public matcher uses fixed weights.

The weights cover the title, covered skills, role tags, the goal, companies you like, a skill-list penalty and a different-specialty penalty.

Each role goes into one group: fits now, a step toward your goal, or a stretch.

The code names are fitsNow, stepTowardGoal and stretch.

There is no pivot group.

This project does not use a locked set of eight factors.

### A trace for each factor

Status: Planned

A trace should show what each factor added or removed.

This project does not write that trace yet.

The matcher writes short reasons, such as a title match or a region.

Those reasons are not a trace of each weight.

### Red flags that veto a role

Status: In progress

Veto rules exist in this repository.

A veto rule returns skip for that posting.

The public matcher does not call those rules yet.

### Fixed rules on the public match

Status: In this app

The public matcher uses fixed rules.

It does not call an SI model.

Your text stays in the browser.

### SI only when a rule cannot decide

Status: In progress

The public match never calls an SI model.

Other tasks in this project can still call an SI model.

A single switch for rules first, then SI, is not finished for every task.

### Agent tools that cannot submit

Status: In this app

The Model Context Protocol (MCP) tool is named match_roles.

It is read-only.

It matches roles on the machine.

It sends nothing.

It cannot submit.

The page tools can find roles, show a CV outline and show an apply pack.

They do not apply.

They do not send.

A person must confirm before the page shows an apply step.

The page still does not submit.

### A2A, AG-UI and ACP

Status: Planned

This repository does not ship A2A, AG-UI or ACP.

career-ops runs inside one coding command-line tool.

These protocols are not a surface in this project yet.

### A public matcher that sends nothing

Status: In this app

You type on this site.

The match runs in your browser.

The site does not send your text.

### Submit only after approval

Status: In progress

This repository can check a signed approval.

It can keep a ledger of application states.

The public page does not submit an application.

A person confirms on the page before an apply step is shown.

That confirm is not a signature yet.

### Visualizer surfaces

Status: Planned

Visualizer has A2UI and AG-UI surfaces.

A person confirms each action.

career-ops shows text in a terminal.

This project does not include those surfaces yet.

## How the work gets done without a coding harness

1. A private engine finds public job postings. It removes duplicates and ranks them.

   Why: he reads a short list, not a feed.

2. Each morning, a helper checks that every posting is still open and not a repeat.

   Why: dead links and double applications waste time.

3. The helper writes one pack per role. A pack holds the form answers, a CV, and a source for each claim.

   Why: every answer has proof.

4. A script checks each pack for gaps and for earlier applications.

   Why: a bad pack stops before he sees it.

5. A script copies a redacted version into git. It removes contact data and fails if it finds any.

   Why: his other machines can read packs without private data.

6. The helper shows him one ordered list and asks for approval.

   Why: he makes one clear decision.

7. He submits the form himself. The tools stop before Submit. A live submit needs a signed approval.

   Why: only he can send an application.

8. The helper reads confirmation emails and updates the ledger and tracker only on that proof.

   Why: the record matches what happened.

9. A follow-up list shows what needs a reminder.

   Why: no application is forgotten.

The public collab-finder app uses the same rule: approval before any submit.

Evidence covers about 4 Sep to 5 Nov 2026.

## Summary

career-ops is broader: it covers preparation, follow-ups and fact checks.

This project is stronger on auditability, a low SI cost and safe access for agents.
