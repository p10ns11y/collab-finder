export const CAREER_OPS_URL = 'https://github.com/career-ops-hq/career-ops';
export const VISUALIZER_URL = 'https://github.com/p10ns11y/visualizer';

export type Status = 'In this app' | 'In progress' | 'Planned';

export type CompareItem = {
  readonly title: string;
  readonly status: Status;
  readonly text: readonly string[];
};

export const pageTitle = 'Compare with career-ops';

export const intro: readonly string[] = [
  'kanithanj.ai is the public site for collab-finder.',
  'This page compares it with career-ops and with Visualizer.',
  'career-ops is an open project.',
  'It helps a person prepare, apply and follow up.',
  'Thank you to the career-ops maintainers for that open work.',
];

export const statusHelp: readonly { status: Status; text: string }[] = [
  { status: 'In this app', text: 'The behavior is in this project and the public site uses it.' },
  { status: 'In progress', text: 'Part of the work is in this repository. The public site does not finish it.' },
  { status: 'Planned', text: 'This repository does not have it yet.' },
];

export const sectionBorrow = 'What collab-finder could borrow from career-ops';

export const borrowFromCareerOps: readonly CompareItem[] = [
  {
    title: 'Interview practice',
    status: 'Planned',
    text: [
      'career-ops lets you practice and get feedback.',
      'It keeps a story bank.',
      'It keeps debriefs.',
      'This project has no practice set, no story bank and no debrief.',
    ],
  },
  {
    title: 'A check that blocks numbers missing from the CV',
    status: 'Planned',
    text: [
      'career-ops blocks a number that is not in the CV.',
      'This project does not block a number that is missing from the CV.',
    ],
  },
  {
    title: 'Tracking after you apply',
    status: 'In progress',
    text: [
      'career-ops times the follow-up.',
      'It sorts replies.',
      'It checks whether a score predicted the outcome.',
      'This project can record an outcome.',
      'It can check whether a past application was in the match list.',
      'The public site does not track your applications.',
      'It does not sort replies.',
      'It does not show that a score predicted the result.',
    ],
  },
];

export const sectionShare = 'What career-ops could borrow from collab-finder and Visualizer';

export const shareLead: readonly string[] = [
  'career-ops asks an SI model for a score from 1 to 5.',
  'It does not show a formula.',
  'It runs inside one coding command-line tool.',
  'It prints text in a terminal.',
];

export const borrowFromHere: readonly CompareItem[] = [
  {
    title: 'Fixed weights and three groups',
    status: 'In this app',
    text: [
      'The public matcher uses fixed weights.',
      'The weights cover the title, covered skills, role tags, the goal, companies you like, a skill-list penalty and a different-specialty penalty.',
      'Each role goes into one group: fits now, a step toward your goal, or a stretch.',
      'The code names are fitsNow, stepTowardGoal and stretch.',
      'There is no pivot group.',
      'This project does not use a locked set of eight factors.',
    ],
  },
  {
    title: 'A trace for each factor',
    status: 'Planned',
    text: [
      'A trace should show what each factor added or removed.',
      'This project does not write that trace yet.',
      'The matcher writes short reasons, such as a title match or a region.',
      'Those reasons are not a trace of each weight.',
    ],
  },
  {
    title: 'Red flags that veto a role',
    status: 'In progress',
    text: [
      'Veto rules exist in this repository.',
      'A veto rule returns skip for that posting.',
      'The public matcher does not call those rules yet.',
    ],
  },
  {
    title: 'Fixed rules on the public match',
    status: 'In this app',
    text: [
      'The public matcher uses fixed rules.',
      'It does not call an SI model.',
      'Your text stays in the browser.',
    ],
  },
  {
    title: 'SI only when a rule cannot decide',
    status: 'In progress',
    text: [
      'The public match never calls an SI model.',
      'Other tasks in this project can still call an SI model.',
      'A single switch for rules first, then SI, is not finished for every task.',
    ],
  },
  {
    title: 'Agent tools that cannot submit',
    status: 'In this app',
    text: [
      'The Model Context Protocol (MCP) tool is named match_roles.',
      'It is read-only.',
      'It matches roles on the machine.',
      'It sends nothing.',
      'It cannot submit.',
      'The page tools can find roles, show a CV outline and show an apply pack.',
      'They do not apply.',
      'They do not send.',
      'A person must confirm before the page shows an apply step.',
      'The page still does not submit.',
    ],
  },
  {
    title: 'A2A, AG-UI and ACP',
    status: 'Planned',
    text: [
      'This repository does not ship A2A, AG-UI or ACP.',
      'career-ops runs inside one coding command-line tool.',
      'These protocols are not a surface in this project yet.',
    ],
  },
  {
    title: 'A public matcher that sends nothing',
    status: 'In this app',
    text: [
      'You type on this site.',
      'The match runs in your browser.',
      'The site does not send your text.',
    ],
  },
  {
    title: 'Submit only after approval',
    status: 'In progress',
    text: [
      'This repository can check a signed approval.',
      'It can keep a ledger of application states.',
      'The public page does not submit an application.',
      'A person confirms on the page before an apply step is shown.',
      'That confirm is not a signature yet.',
    ],
  },
  {
    title: 'Visualizer surfaces',
    status: 'Planned',
    text: [
      'Visualizer has A2UI and AG-UI surfaces.',
      'A person confirms each action.',
      'career-ops shows text in a terminal.',
      'This project does not include those surfaces yet.',
    ],
  },
];

export const sectionHarness = 'How the work gets done without a coding harness';

export const harnessSteps: readonly { text: string; why: string }[] = [
  {
    text: 'A private engine finds public job postings. It removes duplicates and ranks them.',
    why: 'he reads a short list, not a feed.',
  },
  {
    text: 'Each morning, a helper checks that every posting is still open and not a repeat.',
    why: 'dead links and double applications waste time.',
  },
  {
    text: 'The helper writes one pack per role. A pack holds the form answers, a CV, and a source for each claim.',
    why: 'every answer has proof.',
  },
  {
    text: 'A script checks each pack for gaps and for earlier applications.',
    why: 'a bad pack stops before he sees it.',
  },
  {
    text: 'A script copies a redacted version into git. It removes contact data and fails if it finds any.',
    why: 'his other machines can read packs without private data.',
  },
  {
    text: 'The helper shows him one ordered list and asks for approval.',
    why: 'he makes one clear decision.',
  },
  {
    text: 'He submits the form himself. The tools stop before Submit. A live submit needs a signed approval.',
    why: 'only he can send an application.',
  },
  {
    text: 'The helper reads confirmation emails and updates the ledger and tracker only on that proof.',
    why: 'the record matches what happened.',
  },
  {
    text: 'A follow-up list shows what needs a reminder.',
    why: 'no application is forgotten.',
  },
];

export const harnessClose: readonly string[] = [
  'The public collab-finder app uses the same rule: approval before any submit.',
  'Evidence covers about 4 Sep to 5 Nov 2026.',
];

export const sectionSummary = 'Summary';

export const summary: readonly [string, string] = [
  'career-ops is broader: it covers preparation, follow-ups and fact checks.',
  'This project is stronger on auditability, a low SI cost and safe access for agents.',
];
