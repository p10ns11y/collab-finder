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
    title: 'Agent tools do not submit today',
    status: 'In progress',
    text: [
      'This public repository ships MCP and WebMCP read tools.',
      'The Model Context Protocol (MCP) tool is named match_roles.',
      'It is read-only.',
      'It matches roles on the machine.',
      'It sends nothing.',
      'The page tools can find roles, show a CV outline and show an apply pack.',
      'They do not apply.',
      'They do not send.',
      'A person must confirm before the page shows an apply step.',
      'The public page does not submit.',
      'Today the private-engine adapters read, rank and prepare.',
      'By design they cannot reach submit.',
      'Only the apply command with a signed approval can submit.',
      'A harness that runs the flow to the end is planned.',
      'It is not built.',
    ],
  },
  {
    title: 'A2A, AG-UI and ACP',
    status: 'In progress',
    text: [
      'This public repository ships MCP and WebMCP read tools.',
      'The desktop app has an ACP client route.',
      'This public repository does not ship A2A or AG-UI.',
      'The private engine ships MCP, ACP, A2A and AG-UI adapters.',
      'A2UI is not in the engine yet.',
      'career-ops runs inside one coding command-line tool.',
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
      'The dry-run stops before Submit.',
      'The private engine has a live submit for Ashby forms.',
      'It runs only after a signed approval.',
      'Harness-driven submit is planned.',
      'It is not built.',
      'This repository can check a signed approval.',
      'It can keep a ledger of application states.',
      'The public page does not submit an application.',
      'A person confirms on the page before an apply step is shown.',
      'That confirm is not a signature yet.',
    ],
  },
  {
    title: 'Visualizer surfaces',
    status: 'In progress',
    text: [
      'Visualizer has A2UI and AG-UI surfaces.',
      'A person confirms each action.',
      'career-ops shows text in a terminal.',
      'The private engine has an AG-UI adapter.',
      'A2UI is not in the engine yet.',
      'This public repository does not include those surfaces yet.',
    ],
  },
];

export const sectionHarness = 'How the work gets done: deterministic code, then any harness';

export type WorkStep = {
  readonly text: string;
  readonly why: string;
};

export type WorkPart = {
  readonly title: string;
  readonly lead: readonly string[];
  readonly steps: readonly WorkStep[];
};

export const workParts: readonly WorkPart[] = [
  {
    title: 'Deterministic code, no harness, no model',
    lead: [
      'This part uses fixed rules.',
      'It does not use a harness.',
      'It does not call an SI model.',
    ],
    steps: [
      {
        text: 'The engine parses board snapshots and finds postings. The step that fetches a board is not in the engine yet. This step is built in part.',
        why: 'He can read a posting that came from a board snapshot.',
      },
      {
        text: 'The daily schedule runs outside the engine.',
        why: 'The engine does not own the clock.',
      },
      {
        text: 'The engine removes duplicates. It uses a normalised URL, a title family and the ledger of earlier applications. This step is built.',
        why: 'He does not see the same role twice.',
      },
      {
        text: 'The engine scores each role with rules. It keeps a short list and a daily cap. This step is built.',
        why: 'He reads a short list, not a feed.',
      },
      {
        text: 'The engine writes one apply pack per role. A pack holds the form answers, a CV and a source for each claim. This step is built.',
        why: 'Every answer has a source.',
      },
      {
        text: 'The engine checks each pack. It publishes a redacted copy with no contact data. This step is built.',
        why: 'A weak pack stops, and the shared copy has no contact data.',
      },
    ],
  },
  {
    title: 'The application flow, in any harness',
    lead: [
      'This flow evaluates packs.',
      'He approves them in a batch.',
      'A browser then fills the form and can submit it.',
      'Human approval is the last step before submit.',
    ],
    steps: [
      {
        text: 'Batch approval is built. A preview page lets him approve or skip each pack. He signs the batch.',
        why: 'He approves or skips each pack, then signs once.',
      },
      {
        text: 'Browser fill is built for Ashby forms only. Headless Chrome runs through Playwright. It stops before Submit by default.',
        why: 'The form is filled, and the dry-run does not press Submit.',
      },
      {
        text: 'A live submit is built for Ashby only. The dry-run stops before Submit. A live submit needs the signed approval, a live flag and rate limits. The limits are per day, per hour and per company. The run checks the pack again just before the click. It then waits for the site confirmation.',
        why: 'Ashby is sent only after he signs, and only inside the limits.',
      },
      {
        text: 'A run stops for a CAPTCHA, an unknown field, a read-back mismatch, a redirect, a duplicate or a kill switch. The CAPTCHA goes to the human. The run does not solve it.',
        why: 'The run stops and hands a CAPTCHA to him.',
      },
      {
        text: 'Reading confirmation emails is outside the engine.',
        why: 'Mail stays outside the engine.',
      },
      {
        text: 'The private engine ships MCP, ACP, A2A and AG-UI adapters. They work, and they deny by default. Today they read, rank and prepare. By design they cannot reach submit. Only the apply command with a signed approval can submit.',
        why: 'A harness can prepare a pack and cannot press Submit.',
      },
      {
        text: 'Harness-driven submit is planned. It is not built. The plan lets Grok Bot, MCP, ACP, AG-UI or A2UI run the flow to the end behind the same signed approval. A2UI is not in the engine yet.',
        why: 'The same signature is the plan for every harness, and that path is not built yet.',
      },
    ],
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
